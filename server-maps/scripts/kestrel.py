"""Rebuild Kestrel Pass with Python 3, including its original GLB scenery."""

import json
import math as M
import random
import subprocess
import sys
import tempfile
from pathlib import Path

from kestrel_art import build_art, cart_sites

R = random.Random(631)
P = M.pi
root = Path(__file__).resolve().parents[1] / "kestrel-pass"
m = {
    "schema": 2,
    "id": "kestrel-pass",
    "environment": {
        "ambient_brightness": 7800,
        "fog_color": 0xB9C7C7,
        "fog_start": 88,
        "fog_end": 205,
    },
}
for key in [
    "spawns",
    "solids",
    "scenery",
    "models",
    "decorations",
    "lights",
    "signs",
    "doors",
    "windows",
    "ladders",
    "flags",
]:
    m[key] = []


def xyz(*v):
    return [round(n, 5) for n in v]


def rot(a):
    return xyz(0, M.sin(a / 2), 0, M.cos(a / 2))


stone = 0x938776
trim = 0xC6B69B
oak = 0x674832
iron = 0x343B3C
slate = 0x485359


def b(x, z, w, d, h, y=0, c=stone, n="stone", a=0):
    m["solids"].append(
        {
            "name": n,
            "pos": xyz(x, y + h / 2, z),
            "size": xyz(w, h, d),
            "color": c,
            "rot": rot(a),
        }
    )


def plant(n, x, z, s=1, a=0, model=False):
    # Keep a break in the distant tree line towards the ruined keep.
    if n == "distant_fir" and x > 84 and -16 < z < 12:
        return
    m["models" if model else "scenery"].append(
        {"name": n, "pos": xyz(x, 0, z), "rot": rot(a), "scale": xyz(s, s, s)}
    )


b(0, 0, 168, 144, 1, -1, 0x73764D, "ground")
sides = (-1, 1)
houses = []
for i in sides:
    b(83.6 * i, 0, 0.8, 144, 3)
    b(0, 71.6 * i, 166.4, 0.8, 3)
    for j in sides:
        x, z = i * 72, j * 44.65
        m["spawns"].append({"pos": [x, z], "yaw": round(i * 1.57, 3)})
        # The spawn ray starts above the map. Leave a real opening over
        # the start, then screen the exit from the far lookouts.
        for side in sides:
            b(i * 65, j * 44 + side * 4, 1, 4, 4, n="wall")
        b(i * 60, j * 44, 0.8, 9.2, 3.2, n="wall")
        b(i * 71, j * 37, 14, 1, 4)
        b(i * 75, j * 54, 8, 1, 1.25)
        # Orchard work yards break oblique fire into the muster courts.
        b(i * 54, j * 42.3, 0.46, 6, 2.45, n="brick")
        b(i * 54, j * 51.25, 0.46, 2.5, 2.65, n="brick")
        b(i * 62, j * 29, 6.2, 1.4, 2.9, n="timber")
        b(i * 69.25, j * 26.9, 2.75, 5.3, 2.7, n="wall")
        b(i * 65, j * 53.25, 0.68, 7.5, 3.1, n="wall")
        b(i * 62.7, j * 52, 4, 0.58, 2.7, n="wall")
        b(i * 61.6, j * 34, 4.65, 1.3, 3.7, n="wood")
        if i * j < 0:
            b(i * 69, j * 54, 4, 1.05, 2.85, n="timber")
            b(i * 56, j * 33.8, 0.53, 7.7, 2.7, n="brick")
        # Bastions guard the four corners, leaving a continuous patrol walk.
        b(i * 29, j * 23, 8, 8, 4)
        for k in (-3, -1, 1, 3):
            b(i * 32.65, j * 23 + k, 0.7, 1.02, 1.34, 4)
            b(i * 29 + k, j * 26.65, 1.35, 0.7, 1.34, 4)
        b(i * 14.5, j * 23, 21, 3.2, 4)
        b(i * 29, j * 11.25, 3.2, 15.5, 4)
        for k in range(10):
            b(i * (5 + 2 * k), j * 24.25, 1.25, 0.7, 1.15, 4)
        for k in range(7):
            b(i * 30.25, j * (5 + 2 * k), 0.7, 1.25, 1.15, 4)
        for t in range(20):
            b(
                i * 25.8,
                j * (10.45 + 0.45 * t),
                2,
                0.45,
                0.2 * (t + 1),
                0,
                stone,
                "step",
            )
        # Staggered farm compounds and orchard walls.
        houses.extend(
            [
                (i * 52, j * (28 + 4 * i * j), i, j),
                (i * (27 + 4 * i * j), j * 51, -i, j),
            ]
        )
        b(i * 45, j * 46, 1, 13, 1.18)
        b(i * 52, j * 53, 15, 1, 2.45)
        b(i * 38, j * 14, 1, 12, 1.4)
        b(i * 14, j * 38, 10, 1, 1.05)
        for x, z in [
            (72, 25),
            (60, 14),
            (41, 61),
            (14, 65),
            (79, 8),
            (57, 58),
            (8, 46),
        ]:
            b(i * x, j * z, 5, 3, R.choice([1.2, 2.4]), 0, stone, "stone", 0.38 * i * j)
        b(i * 80, j * 32, 7, 2, 2.4)
        b(i * 79, j * 60, 10, 2, 1.8)
        b(i * 55, j * 67, 2, 9, 2.2)
        b(i * 21, j * 68, 2, 7, 2.7)
        b(i * 25, j * 34, 5, 2, 2, 0, oak, "wood", 0.3 * i * j)
        b(i * 5, j * 32, 3, 2, 1.4, 0, oak, "wood")
    b(i * 81, 0, 5, 2, 2.3)
    b(0, i * 68, 2, 7, 1.8)
    b(i * 29, 0, 3.2, 7, 1, 3, stone, "lintel")
    b(0, i * 23, 8, 3.2, 1, 3, stone, "lintel")
    b(i * 29, 0, 0.68, 7, 0.8, 4)
    b(0, i * 23, 8, 0.68, 0.8, 4)
    b(i * 47, -i * 2, 2, 10, 2.2)
    b(i * 67, i * 5, 8, 1, 1.25)
    b(i * 6, i * 55, 1, 10, 2)
    b(i * 7, -i * 7, 6, 1, 1.15)
    plant("car", i * 40, i * 32, 1, 0.6 * i)
    plant("bus", i * 13, -i * 60, 1, 1.2)
    plant("tank", i * 56, i * 6, 1, i * P / 2)
houses.extend([(-15, -6, 1, -1), (15, 6, -1, 1)])
for idx, (x, z, i, j) in enumerate(houses):
    c = [0xC3AC84, 0xB67552, 0xCAC1AB, 0xB59A74, 0xAB6449][idx % 5]
    for s in sides:
        # Doors on both long faces, two firing ports on each end.
        if idx in (0, 6):
            for v in sides:
                b(x + s * 5.8, z + v * 3.25, 0.4, 3.5, 2.3, 0, c, "stucco")
        else:
            b(x + s * 5.8, z, 0.4, 10, 1, 0, c, "stucco")
        b(x + s * 5.8, z, 0.4, 10, 1.3, 2.3, c, "stucco")
        for v, l in [] if idx in (0, 6) else [(-4, 2), (0, 3), (4, 2)]:
            b(x + s * 5.8, z + v, 0.4, l, 1.3, 1, c, "stucco")
        for v in sides:
            b(x + v * 3.3, z + s * 4.8, 4.6, 0.4, 3.6, 0, c, "stucco")
        b(x, z + s * 4.8, 2, 0.4, 1.1, 2.5, c, "lintel")
    b(x, z, 12.6, 10.6, 0.3, 3.6, slate, "roof")
    if idx in (2, 4):
        for v in sides:
            b(x + v * 2.7, z + v * 1.0, 0.32, 4.8, 3.6, 0, oak, "wood")
    elif idx in (0, 6):
        for v in sides:
            b(x + v * 2, z + v * 2.5, 2, 1.5, 1.5, 0, oak, "wood")
    elif idx not in (1, 7):
        b(x + i * 2, z, 3, 0.35, 2.5, 0, oak, "wood")
    b(x - i * 4.65, z + j * 2.9, 1.5, 1.5, 1.1, 0, oak, "wood")
# The well and signal tower split the two main axes.
for a in range(12):
    q = P * a / 6
    b(3 * M.sin(q), 3 * M.cos(q), 1.61, 0.55, 1, 0, trim, "stone", q)
b(0, 0, 2.1, 2.1, 7)
for s in sides:
    b(s * 2, 0, 0.5, 4, 2.9, 1, stone, "column")
b(0, 0, 4.6, 4.6, 0.5, 3.9)
# Two timber fire lookouts cover the gate roads. Leave both ladder landings open.
for i in sides:
    x, z = i * 54, -i * 10
    for u in sides:
        for v in sides:
            b(x + u * 2.7, z + v * 2.7, 0.45, 0.45, 8.6, 0, oak, "timber")
        b(x + u * 2.7, z, 0.35, 5, 0.9, 5.8, oak, "wood")
        b(x + u * 2.7, z, 0.36, 5, 0.55, 7.85, oak, "wood")
        m["ladders"].append({"pos": [x, 0, z + u * 3], "height": 5.8, "normal": [0, u]})
        for v in sides:
            b(x + v * 2, z + u * 2.75, 2, 0.3, 0.85, 5.8, oak, "wood")
    b(x, z, 6, 6, 0.35, 5.45, oak, "platform")
    b(x, z, 6.8, 6.8, 0.22, 8.55, slate, "roof")
    b(x + 2 * i, z, 1, 1.8, 1.25, 0, oak, "wood")
    # Exterior routes onto two bastions, between crenellations.
    m["ladders"].append({"pos": [i * 33, 0, i * 23], "height": 4, "normal": [i, 0]})
    for j in sides:
        for side in sides:
            b(i * 71, j * 44 + side * 3.1, 10.5, 3.2, 0.24, 3.8, slate, "roof")
            b(i * 71, j * 44 + side * 2.15, 9.6, 0.24, 0.26, 3.54, oak, "timber")
            for end in sides:
                b(
                    i * 71 + end * 4.6,
                    j * 44 + side * 2.15,
                    0.22,
                    0.24,
                    3.54,
                    0,
                    oak,
                    "post",
                )
        for u in sides:
            for v in sides:
                b(i * 71 + u * 4.6, j * 44 + v * 4, 0.28, 0.28, 3.8, 0, oak, "post")


# Materials and small fixtures. Decoration coordinates use centre height.
def d(x, y, z, w, h, l, c, a=0, tex=None, shape="box", q=None, glow=False):
    mat = {"color": c, "roughness": 0.85, "metallic": 0.5 if c == iron else 0}
    if tex:
        mat["texture"] = tex
    if glow:
        mat["emissive"] = [220, 135, 52]
    item = {
        "shape": shape,
        "material": mat,
        "pos": xyz(x, y, z),
        "size": xyz(w, h, l),
        "rot": q or rot(a),
    }
    if tex:
        item["texture_repeats"] = xyz(
            max(w / 2, 0.01), max(h / 2, 0.01), max(l / 2, 0.01)
        )
    m["decorations"].append(item)


def lean(t):
    return xyz(M.sin(t / 2), 0, 0, M.cos(t / 2))


def roll(t):
    return xyz(0, 0, M.sin(t / 2), M.cos(t / 2))


def lamp(x, y, z, *, lit=True):
    for k in sides:
        d(x, y + 0.21 * k, z, 0.34, 0.08, 0.34, iron)
    d(x, y, z, 0.22, 0.38, 0.22, 0xFFD999, glow=True)
    if not lit:
        return
    m["lights"].append(
        {
            "pos": xyz(x, y - 0.33, z),
            "color": [1, 0.72, 0.44],
            "intensity": 275000,
            "range": 10,
            "radius": 0.18,
        }
    )


def sign(x, y, z, a, text, w=2):
    m["signs"].append(
        {
            "pos": xyz(x, y, z),
            "yaw": round(a, 5),
            "text": text,
            "size": [w, 0.42],
            "paper": 0x203B39,
            "ink": 0xFFE6AE,
        }
    )


def barrel(x, z, y=0):
    b(x, z, 0.65, 0.65, 0.96, y, oak, "wood")
    for k in [0.1, 0.79]:
        d(x, y + k, z, 0.68, 0.066, 0.68, iron)
    d(x + 0.2, y + 0.97, z, 0.12, 0.02, 0.12, iron, shape="cylinder")


def crate(x, z, y=0):
    b(x, z, 1.05, 1.05, 0.94, y, oak, "wood")
    for u in sides:
        for v in sides:
            d(x + u * 0.44, y + 0.47, z + v * 0.51, 0.09, 0.96, 0.08, 0x443425)
        d(x, y + 0.47, z + u * 0.55, 1.2, 0.09, 0.055, 0xB28E61, q=roll(u * 0.65))
        d(x + u * 0.44, y + 0.95, z, 0.085, 0.03, 1.08, iron)


red, blue, ochre = 0xA53826, 0x205361, 0xD18C33
# Setts, wheel tracks and paving are flush with the ground.
d(0, 0.009, 0, 55, 0.018, 43, 0xE3D5BF, tex="cobblestone")
for i in sides:
    d(0, 0.013, i * 43, 6, 0.026, 43, 0xE4C999, tex="track")
    d(i * 51, 0.014, 0, 47, 0.028, 5.6, 0xE0C896, tex="track")
    d(i * 40, 0.011, 0, 5, 0.022, 117, 0xE7D5B8, tex="track")
    d(0, 0.009, i * 42, 122, 0.018, 4, 0xE5CFAC, tex="track")
    for j in sides:
        d(i * 40 + j * 2.35, 0.03, 0, 0.14, 0.035, 116, 0x897358)
        d(i * 20, 0.037, j * 21, 10, 0.07, 0.45, trim)
        for k in range(13):
            d(i * (3.25 + k * 2.05), 0.04, j * 3.4, 1.99, 0.08, 0.32, 0xC0AD8E)
        for k in range(9):
            d(i * 3.4, 0.04, j * (3.25 + k * 2.05), 0.32, 0.08, 1.99, trim)
# Four distinct heraldic gates, radial arch stones, sconces and iron strapping.
for t, label in enumerate(["SOUTH MARKET", "EAST RIDGE", "NORTH MILL", "WEST ORCHARD"]):
    a = t * P / 2
    u, v = round(M.sin(a)), round(M.cos(a))
    r = 29 if u else 23
    col = [red, blue, ochre, 0x486245][t]

    def gate(p, y, f, w, h, l, c, q=None, *, u=u, v=v, r=r, a=a):
        d(u * (r + f) + v * p, y, v * (r + f) - u * p, w, h, l, c, a, q=q)

    for j in sides:
        for k in range(8):
            gate(
                j * 4.68,
                0.275 + k * 0.55,
                1.8,
                1.05 if k % 2 else 1.22,
                0.525,
                0.62,
                trim if k % 3 else 0xB19C79,
            )
        gate(j * 4.68, 4.52, 1.82, 1.54, 0.27, 0.87, iron)
        gate(j * 4.68, 3.04, 2.2, 0.11, 0.85, 0.85, iron)
        lamp(
            u * (r + 2.55) + v * j * 4.68,
            2.64,
            v * (r + 2.55) - u * j * 4.68,
            lit=j == 1,
        )
        gate(j * 6.6, 3.22, 1.72, 1.28, 3.18, 0.08, col)
        gate(j * 6.6, 4.82, 1.72, 1.64, 0.11, 0.17, oak)
        for k in sides:
            gate(j * 6.6 + k * 0.5, 3.22, 1.77, 0.044, 3.1, 0.022, 0xFFCA79)
    # Both sconces share one light, leaving four for the shelter exits.
    m["lights"][-1].update(
        pos=xyz(u * (r + 3.45), 3.12, v * (r + 3.45)), range=12, intensity=510000
    )
    gate(0, 4.06, 1.65, 8, 0.21, 0.23, iron)
    gate(0, 3.55, 1.99, 3.4, 0.68, 0.24, oak)
    # Four small reflective studs identify each gateway after dark.
    for j in sides:
        for h in (1.1, 1.38):
            gate(j * 4.68, h, 2.121, 0.295, 0.074, 0.042, 0xFFCF84)
            m["decorations"][-1]["material"]["emissive"] = [0.94, 0.48, 0.135]
    sign(u * (r + 2.13), 3.55, v * (r + 2.13), a, label, 3.15)
    for j in sides:
        for k in range(4 if u else 6):
            p = j * (8.4 + 3 * k)
            gate(p, 1.9, 1.73, 0.6, 3.8, 0.46, 0x817664)
            gate(p, 3.84, 1.74, 0.81, 0.19, 0.52, trim)
        gate(
            j * (11.25 if u else 14.5),
            0.31,
            1.67,
            15.5 if u else 21,
            0.62,
            0.18,
            0x605649,
        )
# A covered signal belfry and clock, with four faces and a weather vane.
for k in range(6):
    d(0, 4.6 + k * 0.43, 0, 2.8, 0.18, 2.8, oak)
for i in sides:
    for j in sides:
        b(1.7 * i, 1.7 * j, 0.36, 0.36, 3.1, 4.4, oak, "post")
b(0, 0, 4, 4, 3.6, 7.5, trim, "wall")
for y in [7.46, 10.94, 11.3]:
    b(0, 0, 4.65, 4.65, 0.18, y, slate, "ridge")
for k in range(12):
    b(0, 0, 5 - k * 0.39, 5 - k * 0.39, 0.34, 11.48 + 0.34 * k, slate, "roof")
    m["solids"][-1]["collision_only"] = True
# Luminous hour markers sit directly on the brass bezel.
for t in range(4):
    a = t * P / 2
    u, v = round(M.sin(a)), round(M.cos(a))
    for k in range(12):
        q = k * P / 6
        dx = 1.398 * M.sin(q)
        d(
            u * 2.126 + v * dx,
            9.21 + 1.398 * M.cos(q),
            v * 2.126 - u * dx,
            0.09,
            0.09,
            0.09,
            0xFFCE81,
            shape="sphere",
        )
        m["decorations"][-1]["material"]["emissive"] = [1.43, 0.78, 0.26]
m["fountains"] = []
for side in sides:
    d(0, 0.64, side * 1.815, 3.38, 0.14, 1.53, 0x497979, tex="pool")
    m["fountains"].append(
        {
            "surface": [0, 0.86, side * 1.815],
            "size": [3.38, 1.53],
            "color": 0x4E9495,
            "jets": [
                {
                    "spout": [a * 0.58, 1.88, side * 1.51],
                    "land": [a * 0.76, 0.86, side * 2.35],
                }
                for a in sides
            ],
        }
    )


# Inhabited houses with tiled gables, shutters, chimneys and shop interiors.
# Interior coordinates are local to the counter and the open doorway.
# u points towards the counter, v towards the open doorway. Keep the two
# metre centre aisle clear, including the hinged leaf on the opposite side.
def furnish(idx, x, z, i, j):
    def solid(u, v, w, l, height, y=0, c=oak, n="wood"):
        b(x + i * u, z + j * v, w, l, height, y, c, n)

    def prop(u, y, v, w, h, l, c, **kw):
        d(x + i * u, y, z + j * v, w, h, l, c, **kw)

    def painting(u, y, v, width, height, tex):
        prop(u, y, v, width + 0.17, height + 0.17, 0.075, 0x513828)
        prop(u, y, v - 0.05 * M.copysign(1, v), width, height, 0.04, 0xFFF3DF, tex=tex)
        m["decorations"][-1].pop("texture_repeats")

    brass = 0xC39853
    cream = 0xF5EBD4
    bottle = 0x508078
    warm = 0xD6A969
    paint = [
        0x785531,
        0x794134,
        0x344C64,
        0x78623C,
        0x518483,
        0xA06E37,
        0x7D4631,
        0x8E4E41,
        0x38594B,
        0x3E5363,
    ][idx]
    # Plaster ceilings, tie beams, two-tone skirting and window stools.
    prop(0, 3.575, 0, 11.19, 0.045, 9.19, cream, tex="plaster")
    for s in sides:
        solid(0, s * 2.39, 11.19, 0.21, 0.23, 3.33, oak, "beam")
        prop(0, 3.38, s * 4.52, 11.17, 0.23, 0.15, oak)
        prop(0, 2.77, s * 4.55, 2.31, 0.14, 0.08, paint)
        for t in sides:
            prop(3.31 * t, 1.98, s * 4.58, 4.56, 2.57, 0.025, cream, tex="plaster")
            prop(3.31 * t, 0.44, s * 4.55, 4.55, 0.8, 0.075, paint)
            prop(3.31 * t, 0.87, s * 4.52, 4.56, 0.074, 0.11, oak)
            prop(t * 1.065, 1.32, s * 4.52, 0.13, 2.54, 0.12, oak)
            if idx not in (0, 6):
                prop(s * 5.49, 0.973, t * 2.25, 0.25, 0.085, 1.76, 0xD1B795)
                prop(s * 5.565, 2.39, t * 2.25, 0.085, 0.14, 1.72, oak)
        prop(s * 5.565, 2.91, 0, 0.066, 0.77, 9.15, cream, tex="plaster")
        if idx not in (0, 6):
            prop(s * 5.565, 0.46, 0, 0.067, 0.83, 9.08, paint)
        prop(s * 5.51, 3.38, 0, 0.16, 0.22, 9.18, oak)
    # A runner under the through-route and a sunken ceiling rosette.
    if idx not in (0, 6):
        prop(-0.18, 0.076, 0, 1.13, 0.014, 7.77, paint, tex="damask")
        for t in sides:
            prop(-0.18 + 0.492 * t, 0.087, 0, 0.026, 0.008, 7.54, brass)
    prop(0, 3.536, 0, 0.69, 0.08, 0.69, iron, shape="cylinder")
    prop(0, 3.45, 0, 0.47, 0.12, 0.47, brass, shape="cylinder")
    # Different central cover in each through-room. Pockets on each side
    # retain the same approach widths as the original partition.
    if idx not in (0, 2, 4, 6):
        for t in sides:
            if idx in (1, 7):
                prop(2 + t * 1.26, 1.27, 0, 0.13, 2.54, 1.04, oak)
            else:
                prop(2 + t * 1.42, 1.27, 0, 0.13, 2.54, 0.48, oak)
        prop(2, 2.52, 0, 3.15, 0.135, 0.55, 0xB4844E)
        prop(3, 0.935, 3, 2.08, 0.085, 1.08, 0xB3936A, tex="wood")
        for t in sides:
            prop(3, 0.47, 3 + t * 0.51, 1.88, 0.67, 0.037, paint)
            prop(3, 0.79, 3 + t * 0.55, 1.91, 0.039, 0.037, brass)
    # The staggered partitions are placed on a world-space diagonal.
    # Convert that diagonal to room coordinates before mounting fittings.
    diagonal = i * j
    if idx in (2, 4):
        for t in sides:
            for k in sides:
                prop(t * 2.7, 1.79, diagonal * t + 2.32 * k, 0.4, 3.54, 0.15, oak)
                prop(
                    t * 2.92,
                    1.52,
                    diagonal * t * 0.82 + k * 0.69,
                    0.09,
                    0.94,
                    1.27,
                    cream if idx == 2 else bottle,
                )
                for n in range(3):
                    prop(
                        t * 2.98,
                        1.35 + 0.17 * n,
                        diagonal * t * 0.82 + k * 0.69,
                        0.035,
                        0.038,
                        0.72,
                        paint if idx == 2 else cream,
                    )
    if idx == 0:
        # A cider press stands on one of the block tables. The press
        # beam and basket face the two perpendicular entrances.
        for t in sides:
            solid(2 + t * 0.8, 2.5, 0.19, 0.28, 1.44, 1.5, oak, "post")
        solid(2, 2.5, 1.95, 0.36, 0.19, 2.88, oak, "beam")
        solid(2, 2.5, 0.9, 0.9, 0.78, 1.5)
        for k in range(12):
            q = k * P / 6
            prop(
                2 + 0.601 * M.sin(q),
                1.85,
                2.5 + 0.601 * M.cos(q),
                0.09,
                0.66,
                0.05,
                oak,
                a=i * j * q,
            )
        prop(2, 1.85, 2.5, 1.2, 0.7, 1.2, warm, shape="cylinder")
        for h in [1.61, 2.11]:
            prop(2, h, 2.5, 1.23, 0.08, 1.23, iron, shape="cylinder")
        prop(2, 2.26, 2.5, 1.25, 0.13, 1.25, oak, shape="cylinder")
        prop(2, 2.63, 2.5, 0.18, 0.77, 0.18, iron, shape="cylinder")
        prop(2, 2.7, 2.5, 1.08, 0.08, 0.08, brass)
        for a in range(10):
            prop(
                -2 + 0.58 * M.sin(a * 2.4),
                1.64,
                -2.5 + 0.45 * M.cos(a * 2.4),
                0.23,
                0.24,
                0.23,
                red if a % 3 else ochre,
                shape="sphere",
            )
        for u in (-3, -2.25):
            barrel(x + u * i, z + 3.46 * j, 0.067)
    elif idx in (1, 7):
        # Tavern hearth and brick bread oven.
        solid(2, 0, 2.44, 1.03, 2.49, 0.02, 0xAD6A48, "brick")
        for t in sides:
            prop(2, 1.07, t * 0.53, 1.6, 1.32, 0.08, 0x251D19)
            for k in sides:
                prop(2 + k * 0.89, 0.98, t * 0.57, 0.19, 1.53, 0.24, trim)
            prop(2, 0.36, t * 0.59, 2, 0.19, 0.26, trim)
            prop(2, 1.83, t * 0.59, 2.23, 0.13, 0.28, oak)
            for n in range(5):
                prop(
                    1.44 + n * 0.28,
                    0.55,
                    t * 0.6,
                    0.23,
                    0.13,
                    0.23,
                    0xBE4B12,
                    shape="sphere",
                )
                m["decorations"][-1]["material"]["emissive"] = [6.5, 0.65, 0.07]
            if idx == 1:
                for n in range(3):
                    prop(
                        2,
                        0.60 + n * 0.135,
                        t * 0.64,
                        1.24 - n * 0.27,
                        0.10,
                        0.135,
                        0x51321B,
                        q=roll((-1) ** n * 0.16),
                    )
                for n in range(5):
                    h = 0.31 + 0.23 * M.cos(n * 4.9)
                    prop(
                        1.48 + n * 0.255,
                        0.64 + h / 2,
                        t * 0.62,
                        0.16,
                        h,
                        0.13,
                        0xDE611A,
                        shape="sphere",
                    )
                    m["decorations"][-1]["material"]["emissive"] = [7, 0.88, 0.065]
            if idx == 7:
                for h in (0.62, 1.16):
                    prop(2, h, t * 0.64, 1.65, 0.085, 0.22, iron)
                    for n in range(4):
                        prop(
                            1.4 + n * 0.4,
                            h + 0.135,
                            t * 0.63,
                            0.36,
                            0.22,
                            0.21,
                            warm,
                            shape="sphere",
                        )
        if idx == 1:
            painting(3.2, 1.98, 4.49, 2.36, 1.24, "alps")
            for u in [2.4, 2.75, 3.1, 3.6]:
                prop(u, 1.16, 3, 0.18, 0.39, 0.18, bottle, shape="cylinder")
                prop(u, 1.41, 3, 0.085, 0.16, 0.085, bottle, shape="cylinder")
                prop(u, 1.13, 3, 0.19, 0.14, 0.19, cream, shape="cylinder")
        else:
            for n in range(4):
                for t in sides:
                    prop(
                        2.31 + 0.46 * n,
                        1.12,
                        3 + t * 0.21,
                        0.39,
                        0.29,
                        0.34,
                        warm,
                        shape="sphere",
                    )
    elif idx == 2:
        # Mail sorting pigeonholes face the central aisle.
        for t in sides:
            prop(t * 2.52, 1.65, diagonal * t * 0.74, 0.08, 1.58, 3.08, 0x38261E)
            for n in range(7):
                prop(
                    t * 2.41,
                    1.65,
                    diagonal * t * 0.74 + n * 0.5 - 1.5,
                    0.26,
                    1.55,
                    0.055,
                    trim,
                )
            for h in [0.89, 1.38, 1.87, 2.36]:
                prop(t * 2.41, h, diagonal * t * 0.74, 0.26, 0.055, 3.07, oak)
            for k in range(8):
                prop(
                    t * 2.38,
                    0.99 + 0.49 * (k % 3),
                    diagonal * t * 0.74 + 0.5 * ((k * 5) % 6) - 1.25,
                    0.23,
                    0.14,
                    0.38,
                    cream if k % 3 else warm,
                )
    elif idx == 3:
        # Tack room and hay bales, open between both firing ports.
        for t in sides:
            for k in range(4):
                prop(1.05 + k * 0.64, 1.57, 0.2 * t, 0.059, 1.43, 0.07, iron)
                prop(1.05 + k * 0.64, 1.77, 0.33 * t, 0.26, 0.09, 0.3, brass)
            prop(2, 0.83, 0.21 * t, 2.84, 0.13, 0.12, oak)
        for u in [-3.1, -2.03]:
            solid(u, 3.44, 1.05, 1.19, 0.76, 0.06, 0xC39E58, "wood")
            prop(u, 0.46, 3.44, 1.07, 0.75, 1.21, 0xD8AD56, tex="planks")
            for t in sides:
                prop(u + t * 0.31, 0.46, 3.44, 0.05, 0.79, 1.26, 0x503824)
        painting(3.2, 1.98, 4.49, 2.36, 1.24, "hills")
    elif idx == 4:
        # Two field cots have collision underneath the mattresses.
        for t in sides:
            u = t * 4.09
            v = t * 1.24
            solid(u, v, 1.14, 2.32, 0.54, 0.07, iron, "metal")
            prop(u, 0.66, v, 1.18, 0.21, 2.34, cream)
            prop(u, 0.79, v + t * 0.33, 1.15, 0.09, 1.52, 0x6A9691)
            prop(u, 0.82, v - t * 0.81, 1, 0.22, 0.5, cream, shape="sphere")
            for e in sides:
                prop(u, 0.8, v + e * 1.18, 1.22, 0.065, 0.09, iron)
                for k in sides:
                    prop(u + 0.57 * k, 0.55, v + e * 1.18, 0.067, 1.04, 0.068, iron)
            prop(2.51 * t, 1.65, diagonal * t * 0.8, 0.065, 2.49, 3.17, 0xABC4BD)
            for w, h in [(1.26, 0.36), (0.36, 1.26)]:
                prop(2.459 * t, 1.82, diagonal * t * 0.8, 0.05, h, w, 0x216D64)
    elif idx == 5:
        # Paired iron gears on the mill's drive wall.
        for t in sides:
            for u, h, r in [(1.63, 1.12, 0.73), (2.77, 1.73, 0.46)]:
                prop(
                    u,
                    h,
                    t * 0.22,
                    2 * r,
                    0.13,
                    2 * r,
                    iron,
                    q=lean(P / 2),
                    shape="cylinder",
                )
                for k in range(6):
                    prop(u, h, t * 0.3, 1.73 * r, 0.058, 0.07, brass, q=roll(P * k / 6))
                prop(
                    u,
                    h,
                    t * 0.36,
                    0.24,
                    0.18,
                    0.24,
                    brass,
                    q=lean(P / 2),
                    shape="cylinder",
                )
        for k in range(4):
            prop(2.31 + k * 0.46, 1.18, 3, 0.47, 0.53, 0.74, 0xCFB695, shape="sphere")
    elif idx == 6:
        # Bundled cut stock and two clamps on the mill work tables.
        solid(-2, -2.5, 2.30, 0.94, 0.64, 1.5)
        for n in range(5):
            prop(
                -2,
                1.57 + n * 0.13,
                -2.5,
                2.31,
                0.12,
                0.95,
                0xB38557 if n % 2 else 0xCDA673,
                tex="wood",
            )
        for t in sides:
            prop(-2 + t * 0.67, 1.84, -2.5, 0.1, 0.69, 0.98, iron)
            prop(2 + t * 0.84, 1.6, 2.5, 0.14, 0.32, 1.14, iron)
        prop(2, 1.55, 2.5, 1.48, 0.083, 0.77, 0xC5A274)
    elif idx == 8:
        # Brass pulls on the filing cabinets, atlas and a reading lamp.
        for t in sides:
            for k in range(3):
                for n in range(5):
                    u, h = 1.12 + 0.88 * k, 0.39 + 0.43 * n
                    prop(
                        u,
                        h,
                        t * 0.21,
                        0.82,
                        0.39,
                        0.076,
                        0x916144 if n % 2 else 0x885738,
                        tex="wood",
                    )
                    prop(u, h, t * 0.26, 0.23, 0.053, 0.065, brass)
        painting(3, 1.92, 4.49, 2.65, 1.33, "canal")
        for k in range(4):
            prop(2.68, 0.993 + k * 0.009, 3, 0.92, 0.008, 0.62, cream, a=0.08 * k)
        prop(3.61, 1.25, 3, 0.055, 0.55, 0.055, brass)
        prop(3.61, 1.54, 3, 0.53, 0.21, 0.37, 0x34735B, shape="cylinder")
        prop(3.61, 1.01, 3, 0.32, 0.07, 0.29, brass, shape="cylinder")
    else:
        # Radio desk and four metal equipment lockers.
        for t in sides:
            for k in range(4):
                u = 1.04 + k * 0.64
                prop(u, 1.27, 0.21 * t, 0.605, 2.26, 0.12, paint, tex="metal_shutter")
                prop(u + 0.2, 1.11, 0.29 * t, 0.054, 0.21, 0.054, brass)
                prop(u, 1.91, 0.29 * t, 0.23, 0.105, 0.04, cream)
                for h in [2.16, 2.24]:
                    prop(u, h, 0.29 * t, 0.33, 0.028, 0.05, iron)
        prop(3, 1.25, 3, 1.61, 0.55, 0.61, iron)
        for t in sides:
            prop(2.65, 1.29, 3 + t * 0.32, 0.65, 0.24, 0.04, 0x568B78)
            for k in range(3):
                prop(
                    3.21 + 0.18 * k,
                    1.26,
                    3 + t * 0.35,
                    0.105,
                    0.11,
                    0.105,
                    trim,
                    shape="sphere",
                )
        prop(3.68, 1.97, 3, 0.025, 1, 0.025, iron)
        prop(3, 1.98, 4.53, 2.76, 1.26, 0.066, paint)
        for k in range(4):
            prop(2.44 + 0.43 * k, 1.93, 4.48, 0.34, 0.82, 0.06, cream)

    # Trade fixtures stay on the existing cover. Let players identify a
    # room from either entrance, even when the shop sign is behind them.
    if idx == 3:
        # Leather bridles hung from the tack rail.
        for t in sides:
            for n in range(3):
                u = 1.27 + 0.714 * n
                prop(u, 2.1, t * 0.318, 0.068, 0.07, 0.29, brass)
                for k in range(16):
                    q = P * k / 8
                    prop(
                        u + 0.22 * M.cos(q),
                        1.69 + 0.41 * M.sin(q),
                        t * 0.423,
                        0.055,
                        0.17,
                        0.047,
                        0xBC7544,
                        q=roll(i * q),
                    )
                prop(u, 1.44, 0.456 * t, 0.403, 0.054, 0.04, brass)
                prop(u, 1.28, 0.45 * t, 0.102, 0.107, 0.049, brass)
    elif idx == 6:
        # Approximate the exposed portion of the blade above the worktop.
        for y, w, h in [(1.50, 1.21, 0.45), (1.95, 0.96, 0.23), (2.18, 0.55, 0.13)]:
            solid(2, 2.5, w, 0.092, h, y, iron, "metal")
            m["solids"][-1]["collision_only"] = True
        # Toothed circular saw mounted between the clamps.
        prop(2, 1.68, 2.5, 1.26, 0.092, 1.26, 0x899296, shape="cylinder", q=lean(P / 2))
        for n in range(15):
            q = P * n / 14
            prop(
                2 + 0.632 * M.cos(q),
                1.68 + 0.632 * M.sin(q),
                2.5,
                0.134,
                0.125,
                0.082,
                0x939FA1,
                q=roll(i * (q + 0.21)),
            )
        for t in sides:
            prop(
                2,
                1.72,
                2.5 + t * 0.09,
                0.24,
                0.14,
                0.24,
                iron,
                shape="cylinder",
                q=lean(P / 2),
            )
    elif idx == 8:
        # Atlas cases and rolled charts along the top of the filing island.
        for n in range(14):
            h = 0.30 + 0.043 * (n * 7 % 5)
            u = 0.77 + 0.118 * n
            c = (0x693929, 0x345348, 0xA5864A, 0x75463B)[n % 4]
            prop(u, 2.59 + h / 2, 0, 0.108, h, 0.38, c)
            for t in sides:
                prop(u, 2.69, 0.195 * t, 0.092, 0.032, 0.016, brass)
        for t in sides:
            for n in range(2):
                prop(
                    2.98,
                    2.695 + n * 0.196,
                    0.105 * t,
                    0.187,
                    0.79,
                    0.187,
                    cream,
                    shape="cylinder",
                    q=roll(P / 2),
                )
            # Folded survey sheet, contour lines and two brass pins.
            prop(2.47, 1.58, 0.317 * t, 1.33, 1.09, 0.025, 0xF1D6A1)
            for k in range(3):
                prop(
                    2.45,
                    1.58,
                    0.336 * t,
                    0.52 + k * 0.22,
                    0.022,
                    0.42 + k * 0.22,
                    0xB7B780,
                    shape="cylinder",
                    q=lean(P / 2),
                )
            for k in sides:
                prop(
                    2.47 + 0.54 * k,
                    2.02,
                    0.37 * t,
                    0.066,
                    0.066,
                    0.055,
                    brass,
                    shape="sphere",
                )
                prop(
                    2.47 + 0.17 * k,
                    1.61,
                    0.376 * t,
                    0.55,
                    0.027,
                    0.02,
                    0x854331,
                    q=roll(k * 0.52),
                )
            prop(2.47, 1.73, 0.394 * t, 0.115, 0.115, 0.045, 0x954025, shape="sphere")
    elif idx == 9:
        # Stencilled chevrons, two strapped radio cases and a rooftop aerial
        # feed on the locker bank.
        for t in sides:
            for n in range(3):
                for k in sides:
                    prop(
                        2 + 0.225 * k,
                        1.34 + 0.174 * n,
                        0.315 * t,
                        0.516,
                        0.092,
                        0.035,
                        0xE5B564,
                        q=roll(k * i * 0.51),
                    )
            prop(1.91 + t * 0.66, 2.77, 0, 1.19, 0.36, 0.48, 0x485437)
            for k in sides:
                prop(1.91 + t * 0.66 + k * 0.37, 2.77, 0, 0.083, 0.392, 0.506, 0x342C24)
                prop(1.91 + t * 0.66, 2.81, 0.247 * k, 0.27, 0.077, 0.037, brass)
        prop(2.99, 2.78, 0, 0.176, 0.4, 0.176, iron, shape="cylinder")
        prop(2.99, 3.25, 0, 0.031, 0.61, 0.031, iron)
    elif idx == 4:
        for t in sides:
            # Glass saline bottle, drip line and hook at each bed head.
            u, v = t * 3.59, t * 0.19
            prop(u, 1.49, v, 0.033, 1.93, 0.033, iron)
            prop(u + 0.13 * t, 2.435, v, 0.297, 0.036, 0.033, iron)
            prop(
                u + 0.244 * t, 2.178, v, 0.146, 0.48, 0.146, 0x94BAB0, shape="cylinder"
            )
            prop(u + 0.244 * t, 2.15, v, 0.15, 0.167, 0.15, cream, shape="cylinder")
            prop(u + 0.244 * t, 1.414, v, 0.014, 1.065, 0.014, 0xA5CCBF)
    elif idx in (1, 7):
        # The tavern has a flue and copper pots. The bakery has a cooling
        # rack with flour-dusted loaves above the oven.
        if idx == 1:
            prop(2, 3.06, 0, 0.77, 1.01, 0.54, iron, shape="cylinder")
            for h in (2.66, 3.34):
                prop(2, h, 0, 0.83, 0.079, 0.62, brass, shape="cylinder")
            for t in sides:
                for k in (-1, 0, 1):
                    prop(
                        2 + k * 0.48,
                        2.14,
                        t * 0.573,
                        0.359,
                        0.11,
                        0.359,
                        0xB36436,
                        shape="cylinder",
                        q=lean(P / 2),
                    )
                    prop(2 + k * 0.48, 2.35, t * 0.57, 0.04, 0.206, 0.042, iron)
        else:
            for t in sides:
                prop(2 + 1.18 * t, 2.91, 0, 0.069, 0.65, 0.49, oak)
            for h in (2.62, 2.94):
                prop(2, h, 0, 2.41, 0.054, 0.51, oak)
                for k in range(5):
                    prop(
                        1.1 + k * 0.45,
                        h + 0.145,
                        0,
                        0.407,
                        0.24,
                        0.43,
                        0xE6B66E,
                        shape="sphere",
                    )
                    prop(
                        1.1 + k * 0.45,
                        h + 0.249,
                        0,
                        0.194,
                        0.034,
                        0.114,
                        cream,
                        shape="sphere",
                    )


labels = [
    "CIDER PRESS",
    "THE FOX",
    "POST OFFICE",
    "STABLES",
    "INFIRMARY",
    "MILL",
    "SAWMILL",
    "BAKERY",
    "ARCHIVES",
    "GUARD HOUSE",
]
for idx, (x, z, i, j) in enumerate(houses):
    color = [red, blue, 0x3C5A45, ochre, 0x683435][idx % 5]
    d(x, 0.038, z, 11.2, 0.055, 9.2, 0xECDBC4, tex="planks")
    pitch = [0.32, 0.45, 0.25, 0.37][idx % 4]
    rise = 5.45 * M.tan(pitch)
    for s in sides:
        # Gable roof slopes, solid for bullets.
        b(
            x,
            z + s * 2.725,
            13.2,
            5.48 / M.cos(pitch),
            0.2,
            3.89 + rise / 2,
            slate,
            "roof",
        )
        m["solids"][-1]["rot"] = lean(s * pitch)
        for k in range(8):
            span = 10 - (k + 0.5) * 1.25
            b(x + s * 5.8, z, 0.4, span, rise / 8, 3.9 + k * rise / 8, trim, "gable")
        for k in range(9):
            d(x + s * 6.055, 3.62, z + k - 4, 0.42, 0.24, 0.21, oak)
        for v in sides:
            d(x + v * 5.59, 1.82, z + s * 5.04, 0.29, 3.64, 0.19, oak)
            d(x + v * 1.1, 1.34, z + s * 5.04, 0.2, 2.68, 0.2, oak)
            if idx not in (0, 6):
                wz = z + v * 2.25
                m["windows"].append(
                    {
                        "pos": xyz(x + s * 5.82, 1.65, wz),
                        "rot": rot(P / 2),
                        "size": [1.49, 1.29, 0.025],
                        "color": 0x577380,
                    }
                )
                for k in sides:
                    d(x + s * 6.04, 1.65, wz + k * 1.08, 0.12, 1.43, 0.56, color)
                    for n in range(5):
                        d(
                            x + s * 6.12,
                            1.15 + n * 0.25,
                            wz + k * 1.08,
                            0.06,
                            0.044,
                            0.52,
                            iron,
                        )
                    d(x + s * 6.03, 1.65 + k * 0.7, wz, 0.32, 0.12, 1.76, trim)
        d(x, 3.42, z + s * 5.06, 12.4, 0.23, 0.19, oak)
        d(x, 2.61, z + s * 5.04, 2.42, 0.19, 0.22, oak)
        d(x, 2.47, z + s * 6.21, 2.62, 0.52, 0.09, oak)
        sign(x, 2.47, z + s * 6.27, 0 if s == 1 else P, labels[idx], 2.42)
        for k in range(7):
            d(x + 2 * k - 6, 3.38, z + s * 5.23, 0.14, 0.33, 0.56, oak)
        for k in range(3 if idx not in (4, 8, 9) else 0):
            d(x + 3.26 * s, 1.6 + k * 0.4, z + s * 5.04, 2.2, 0.09, 0.15, color)
    b(x, z, 13.42, 0.35, 0.29, 3.86 + rise, oak, "ridge")
    b(x + i * 3.8, z + 1, 0.91, 0.86, 1.9, 3.4 + rise, 0x974933, "brick")
    b(x + i * 3.8, z + 1, 1.1, 1.04, 0.21, 5.3 + rise, iron, "stone")
    if idx not in (0, 6):
        m["doors"].append(
            {
                "hinge": xyz(x - 1, 0.04, z - j * 4.8),
                "yaw": 0,
                "size": [2, 2.43, 0.085],
                "swing": round(-j * P / 2, 5),
                "color": color,
                "painted": True,
            }
        )
    lamp(x, 3.27, z)
    m["lights"][-1].update(
        intensity=490000,
        range=8,
        color=([0.72, 0.91, 1.0] if idx in (2, 4, 9) else [1.0, 0.79, 0.55]),
    )
    # Shelves, supplies, counter and pinned notices.
    for k in range(4):
        b(x + 3 * i, z - 4.1 * j, 3, 0.68, 0.09, 0.44 + 0.65 * k, oak, "wood")
        for n in range(6):
            h = R.uniform(0.18, 0.49)
            d(
                x + i * (1.85 + n * 0.43),
                0.53 + 0.65 * k + h / 2,
                z - 4.1 * j,
                0.35,
                h,
                0.37,
                R.choice([color, trim, oak, iron, 0x927453]),
            )
    for k in sides:
        b(x + i * 3 + k * 1.46, z - 4.1 * j, 0.1, 0.68, 2.6, 0, oak, "wood")
    d(x - 3 * i, 1.7, z - 4.54 * j, 2, 0.98, 0.04, oak)
    for k in range(5):
        d(
            x - i * 3 + k * 0.32 - 0.64,
            1.7 + R.uniform(-0.12, 0.12),
            z - 4.5 * j,
            0.28,
            0.52,
            0.025,
            0xE2D6BB,
            q=roll(R.uniform(-0.12, 0.12)),
        )
    if idx not in (0, 2, 4, 6):
        b(x + i * 3, z + j * 3, 2, 1, 0.91, 0, oak, "counter")
    furnish(idx, x, z, i, j)

produce = random.Random(9203)
# Arcades of striped produce stalls on diagonal corners of the square.
for i in sides:
    for num in range(3):
        x, z = i * (5.6 + 5.25 * num), -i * 15.8
        hue = [red, blue, ochre][num]
        for j in sides:
            for k in sides:
                b(x + j * 2, z + 1.15 * k, 0.14, 0.14, 3, 0, oak, "post")
            b(x, z + j * 1.14, 4.35, 0.17, 0.16, 2.77, oak, "beam")
        b(x, z + i * 0.86, 4.2, 0.98, 0.91, 0, oak, "counter")
        for k in range(11):
            a = x + (k - 5) * 0.406
            c = hue if k % 2 else 0xFFE6BE
            d(a, 2.94, z, 0.407, 0.07, 3.3, c, q=lean(0.12 * i))
            d(a, 2.54, z + i * 1.64, 0.407, 0.44, 0.06, c)
            d(a, 0.51, z + i * 1.365, 0.29, 0.8, 0.044, 0xB68B58)
        # Reserve a full display per stall so a scale replacing two trays
        # does not change the tree distribution further down the road.
        fruit_sizes = [R.uniform(0.192, 0.218) for _ in range(36)]
        for k in range(4):
            if num == 1 and k in (1, 2):
                continue
            a = x + (0.94 * k - 1.42)
            d(a, 0.962, z + 0.86 * i, 0.9, 0.09, 0.8, 0xB08555)
            for u in range(3):
                for v in range(3):
                    diameter = fruit_sizes[k * 9 + u * 3 + v]
                    d(
                        a + 0.25 * (u - 1) + produce.uniform(-0.027, 0.027),
                        1.007 + diameter / 2,
                        z + 0.86 * i + (v - 1) * 0.23 + produce.uniform(-0.015, 0.015),
                        produce.uniform(0.183, 0.216),
                        diameter,
                        produce.uniform(0.19, 0.217),
                        [0xB83922, 0xE89E37, 0x899942, 0x6A3645][(num + k) % 4],
                        shape="sphere",
                    )
        if num == 1:
            lamp(x, 2.48, z)
        barrel(x + i * 1.4, z - 0.45 * i)
    for j in sides:
        crate(i * 20, j * 15)
        crate(i * 21.1, j * 15)
        crate(i * 20.55, j * 15, 0.94)
        barrel(i * 20, j * 16.1)
        # Bastion caps, inner cover and different roof silhouettes.
        x, z = i * 29, j * 23
        if i * j < 0:
            for u in sides:
                for v in sides:
                    b(x + 2.55 * u, z + 2.55 * v, 0.24, 0.24, 3.42, 4, oak, "post")
            for k in range(7):
                b(x, z, 7 - 0.9 * k, 7 - 0.9 * k, 0.33, 7.36 + k * 0.33, slate, "roof")
            d(x, 10.05, z, 0.12, 1.3, 0.12, iron)
            d(x, 10.74, z, 0.36, 0.4, 0.36, ochre, shape="sphere")
        else:
            b(x - 1 * i, z + 2.3 * j, 0.14, 0.14, 5, 4, iron, "metal")
            m["flags"].append(
                {
                    "hoist": xyz(x - i, 8.9, z + j * 2.3),
                    "size": [2.5, 1.36],
                    "yaw": 0.38,
                    "design": "us",
                }
            )
        b(x + 0.58 * i, z - 2.7 * j, 2.45, 0.46, 0.91, 4, trim, "parapet")
        for k in range(2, 12):
            d(i * (5 + k * 1.69), 3.93, j * 24.65, 1.65, 0.18, 0.23, trim)
        # Raised beds and orchard rows.
        for n in range(3):
            px, pz = i * (49 + n * 4.5), j * 47
            b(px, pz, 3.55, 1.64, 0.45, 0, oak, "wood")
            d(px, 0.46, pz, 3.34, 0.08, 1.48, 0x513922)
            for f in range(5):
                plant("fern02", px - 1.25 + 0.64 * f, pz, 0.52, R.random() * 6, True)
                m["models"][-1]["pos"][1] = 0.48
        for n in range(4):
            x, z = i * (29.5 + n * 1.22), j * 35
            crate(x, z)
            if n == 1:
                crate(x, z, 0.94)
        # Storage in each spawn shelter, clear of the actual start.
        for n in range(3):
            crate(i * (68 + n * 1.15), j * 47)
        barrel(i * 74, j * 41)
        for side in sides:
            for k in range(3):
                d(i * 71, 3.65, j * 44 + side * (2.6 + k * 0.7), 9.5, 0.28, 0.18, oak)
        for k in range(4):
            d(i * (68 + k * 2), 3.38, j * 48, 0.61, 0.45, 0.08, red if i < 0 else blue)
        # Planked fences stop short of the old stone field walls.
        for k in range(4):
            b(i * (47 + k * 2), j * 16, 0.17, 0.17, 1.32, 0, oak, "post")
        for h in [0.38, 0.91]:
            b(i * 50, j * 16, 6.1, 0.16, 0.17, h, oak, "rail")
    # Lookout knee braces, roof trim, signal panels and binocular shelf.
    x, z = i * 54, -i * 10
    for j in sides:
        for k in sides:
            d(x + j * 2.7, 4.45, z + k * 1.89, 0.26, 0.23, 2.38, oak, q=lean(k * 0.83))
            d(x + j * 1.89, 4.45, z + k * 2.7, 2.38, 0.23, 0.26, oak, q=roll(-j * 0.83))
        d(x + j * 2.93, 6.21, z, 0.05, 0.62, 3.5, blue if i == 1 else red)
        d(x, 8.38, z + j * 2.87, 6.28, 0.32, 0.28, oak)
    sign(x, 8.34, z + 3.03, 0, "FIRE WATCH", 2.55)
    b(x - i * 2.16, z, 0.61, 2.4, 0.1, 6.64, oak, "wood")
    lamp(x, 8.18, z, lit=False)
    # Stack of logs outside the yard.
    for n in range(3):
        for k in range(4 - n):
            x, z = i * 64, i * (19 + k * 0.52 + n * 0.26)
            b(x, z, 5, 0.43, 0.42, n * 0.45, oak, "wood")
            d(
                x,
                0.235 + n * 0.45,
                z,
                0.52,
                5.08,
                0.52,
                0x805838,
                shape="cylinder",
                q=roll(P / 2),
            )
            for f in sides:
                d(
                    x + f * 2.55,
                    0.235 + n * 0.45,
                    z,
                    0.42,
                    0.04,
                    0.42,
                    0xD1A777,
                    shape="cylinder",
                    q=roll(P / 2),
                )
    # Hand carts with spoked wheels.
    for x, z in cart_sites(i):
        # Leave daylight and working low shot lines either side of the axle.
        b(x, z, 2.8, 1.44, 0.16, 0.56, oak, "wood")
        b(x, z, 0.15, 1.97, 0.145, 0.468, iron, "metal")
        for t in sides:
            b(x + t * 1.35, z, 0.1, 1.29, 0.43, 0.72, oak, "wood")
            b(x - 1.11 * i, z + t * 0.53, 0.115, 0.115, 0.56, 0, oak, "wood")
            b(x + 1.88 * i, z + t * 0.53, 1.44, 0.12, 0.12, 0.64, oak, "wood")
        for j in sides:
            b(x, z + 0.69 * j, 2.8, 0.1, 0.56, 0.72, oak, "wood")
            d(
                x,
                0.55,
                z + j * 0.86,
                1.12,
                0.14,
                1.12,
                iron,
                shape="cylinder",
                q=lean(P / 2),
            )
            for k in range(6):
                d(x, 0.55, z + j * 0.95, 1.03, 0.06, 0.04, 0xC3A377, q=roll(P * k / 6))
            # Three stacked widths approximate the solid wheel without
            # filling in the corners of its bounding box.
            for base, w, h in [
                (0, 0.72, 0.205),
                (0.205, 1.07, 0.69),
                (0.895, 0.72, 0.21),
            ]:
                b(x, z + j * 0.86, w, 0.156, h, base, iron, "metal")
                m["solids"][-1]["collision_only"] = True
        for k in range(8):
            d(
                x + R.uniform(-1, 1),
                0.93,
                z + R.uniform(-0.32, 0.32),
                0.58,
                0.46,
                0.48,
                0xC6AB7B,
                shape="sphere",
            )
# Mill sails, a cooper's water tank, stacked firewood and a mill yard.
x, z, _, _ = houses[5]
for k in range(9):
    b(x, z, 4 - k * 0.18, 4 - k * 0.18, 0.7, 4.85 + k * 0.7, trim, "wall")
b(x, z, 3.45, 3.45, 0.43, 11.15, slate, "roof")
d(x, 8.55, z + 3, 0.52, 4.9, 0.52, iron, shape="cylinder", q=lean(P / 2))
for k in range(4):
    a = k * P / 2 + 0.39

    def vane(l, r, w, h, c, *, a=a):
        d(
            x + l * M.cos(a) - r * M.sin(a),
            8.55 + l * M.sin(a) + r * M.cos(a),
            z + 5.52,
            w,
            h,
            0.12,
            c,
            q=roll(a),
        )

    vane(2.31, 0, 4.62, 0.19, oak)
    vane(3.1, 0.58, 2.96, 0.97, 0xE7D2A4)
    for t in range(7):
        vane(1.7 + t * 0.47, 0.55, 0.065, 1.16, oak)
x, z, _, _ = houses[3]
b(x, z, 3, 3, 3.1, 5, oak, "wood")
d(x, 6.55, z, 4.35, 3.1, 4.35, 0x664737, shape="cylinder")
for h in [5, 5.5, 7.6, 8.1]:
    d(x, h, z, 4.46, 0.17, 4.46, iron, shape="cylinder")
for n, (x, z, i, j) in enumerate(houses):
    # Gable framing, shop awnings, stone footings.
    for u in sides:
        for v in sides:
            d(x + 3.55 * v, 0.26, z + 5.065 * u, 4.84, 0.5, 0.1, 0x877666)
            d(x + 6.04 * u, 4.14, z + v * 1.65, 0.16, 0.47, 1.42, oak)
        d(x + 6.04 * u, 4.49, z, 0.18, 1.4, 0.21, oak)
        for k in range(9):
            c = [red, blue, ochre][n % 3] if k % 2 else 0xF1DFB8
            d(
                x + (k - 4) * 0.36,
                2.76,
                z + 5.58 * u,
                0.361,
                0.09,
                1.22,
                c,
                q=lean(u * 0.29),
            )
            d(x + (k - 4) * 0.36, 2.47, z + 6.15 * u, 0.361, 0.24, 0.08, c)
    barrel(x + i * 4, z - j * 6)
    if n < 8:
        crate(x - i * 4, z + j * 6.4)


# Soft planting follows the field margins. Keep collision trunks out of lanes.
def free(x, z, r):
    # Wall collision alone leaves the open interior eligible for planting.
    for hx, hz, _, _ in houses:
        if abs(x - hx) < 6.62 + r and abs(z - hz) < 5.45 + r:
            return False
    if abs(x) > 82 - r or abs(z) > 70 - r:
        return False
    if abs(x) < 34 + r and abs(z) < 28 + r:
        return False
    if abs(x) > 62 and 35 < abs(z) < 53:
        return False
    if (
        abs(z) < 3 + r
        or abs(x) < 3 + r
        or abs(abs(x) - 40) < 2.5 + r
        or abs(abs(z) - 42) < 2 + r
    ):
        return False
    for s in obstacles:
        u, v, w, l, co, si = s
        if (
            abs((x - u) * co - (z - v) * si) < w + r
            and abs((x - u) * si + (z - v) * co) < l + r
        ):
            return False
    return True


obstacles = []
for s in m["solids"][1:]:
    x, y, z = s["pos"]
    w, h, l = s["size"]
    if y - h / 2 > 3:
        continue
    a = 2 * M.asin(s["rot"][1])
    obstacles.append((x, z, w / 2, l / 2, M.cos(a), M.sin(a)))
for s in m["scenery"]:
    x, _, z = s["pos"]
    obstacles.append((x, z, 6, 6, 1, 0))
for s in m["ladders"]:
    x, _, z = s["pos"]
    obstacles.append((x, z, 2, 2, 1, 0))
trees = []
for _ in range(3200):
    x, z = R.uniform(-81, 81), R.uniform(-69, 69)
    if not free(x, z, 1.65) or any((x - u) ** 2 + (z - v) ** 2 < 15 for u, v in trees):
        continue
    if abs(x) < 64 and abs(z) < 53 and R.random() < 0.78:
        continue
    trees.append((x, z))
    plant(
        R.choice(["fir", "pine", "fir", "birch"]),
        x,
        z,
        R.uniform(0.68, 1.21),
        R.random() * 6,
    )
    if len(trees) >= 126:
        break
for i in sides:
    for k in range(32):
        plant(
            "distant_fir",
            i * R.uniform(85, 96),
            R.uniform(-78, 78),
            R.uniform(1, 1.95),
            R.random() * 6,
            True,
        )
        plant(
            "distant_fir",
            R.uniform(-85, 85),
            i * R.uniform(75, 84),
            R.uniform(1, 1.8),
            R.random() * 6,
            True,
        )
    # Ivy and wildflowers at the curtain wall.
    for j in sides:
        for k in range(17):
            x, z = i * (8 + k * 0.96), j * 25.55
            plant(
                R.choice(["shrub03", "fern02", "grass"]),
                x,
                z,
                R.uniform(0.53, 1.02),
                R.random() * 6,
                True,
            )
        for k in range(11):
            plant("shrub02", i * 31.6, j * (8 + k), 0.8, R.random() * 6, True)
        # Bastion quoins and tapered buttresses.
        for k in range(8):
            d(
                i * 32.86,
                0.24 + 0.5 * k,
                j * 26.86,
                0.52 if k % 2 else 0.86,
                0.47,
                0.86 if k % 2 else 0.52,
                trim,
            )
        for k in range(5):
            d(i * (25.85 + 1.55 * k), 3.97, j * 27.06, 1.51, 0.19, 0.28, trim)
            d(i * 33.06, 3.97, j * (19.85 + 1.55 * k), 0.28, 0.19, 1.51, trim)
for _ in range(3300):
    x, z = R.uniform(-81, 81), R.uniform(-69, 69)
    if free(x, z, 0.18):
        plant(
            R.choice(
                ["shrub02", "shrub04", "fern02", "grass", "grass", "grass", "shrub03"]
            ),
            x,
            z,
            R.uniform(0.38, 0.95),
            R.random() * 6,
            True,
        )
    if len(m["models"]) >= 1120:
        break
# Greenery on the square, each stone planter doubles as low cover.
for i in sides:
    for x, z in [(i * 20, -i * 6), (i * 7, i * 7), (i * 8, -i * 9)]:
        b(x, z, 2.4, 1.84, 0.62, 0, trim, "wall")
        d(x, 0.63, z, 2.24, 0.06, 1.66, 0x483A32)
        plant("privet", x, z, 0.8, 0, True)
        m["models"][-1]["pos"][1] = 0.65
        for k in range(18):
            d(
                x + R.uniform(-1, 1),
                R.uniform(0.84, 1.24),
                z + R.uniform(-0.76, 0.76),
                0.13,
                0.14,
                0.13,
                R.choice([ochre, red, trim]),
                shape="sphere",
            )
    # Wrought iron seats with a view onto the clock.
    for j in sides:
        x, z = 5.7 * i, 4.2 * j
        b(x, z, 2.1, 0.55, 0.13, 0.43, oak, "wood")
        b(x, z + 0.27 * j, 2.1, 0.1, 0.48, 0.56, oak, "wood")
        for k in sides:
            b(x + k * 0.83, z, 0.1, 0.51, 0.43, 0, iron, "metal")
for t in range(12):
    a = t * P / 6
    d(3 * M.sin(a), 1.04, 3 * M.cos(a), 1.62, 0.12, 0.65, trim, a)
    d(3 * M.sin(a), 0.18, 3 * M.cos(a), 1.62, 0.24, 0.68, 0x675747, a)
# Trellises, weathered timber siding and reinforcing bands on the large pallets.
for s in m["solids"]:
    x, y, z = s["pos"]
    w, h, l = s["size"]
    if s["name"] == "wood" and w >= 2.9 and l >= 1.8:
        a = 2 * M.asin(s["rot"][1])
        for k in range(1, int(w) + 1):
            u = (k / (int(w) + 1) - 0.5) * w
            d(x + u * M.cos(a), y, z - u * M.sin(a), 0.094, h + 0.04, l + 0.06, iron, a)
        for v in sides:
            d(x, y + v * h * 0.4, z, w + 0.05, 0.092, l + 0.04, 0xA27B4F, a)
# Small ledges and firing rests on the inward face of the fortress.
for i in sides:
    for j in sides:
        for k in range(10):
            d(i * (5 + k * 2), 4.003, j * 24.25, 1.28, 0.082, 0.78, trim)
        for k in range(6):
            x, z = i * (6 + k * 3.54), j * 21.31
            d(x, 1.91, z, 0.42, 3.82, 0.26, 0x867362)
            d(x, 3.74, z, 0.71, 0.24, 0.4, trim)
        for k in range(4):
            d(i * 27.32, 1.88, j * (6 + k * 3.75), 0.19, 3.76, 0.58, 0x7D6953)

# The archives have public notices, the guard house inset shields.
for idx in (8, 9):
    x, z, i, j = houses[idx]
    for s in sides:
        for v in sides:
            a = x + v * 3.35
            if idx == 8:
                d(a, 1.67, z + s * 5.12, 2.38, 1.6, 0.15, oak)
                for k in range(3):
                    px = a + 0.68 * (k - 1)
                    d(px, 1.67, z + s * 5.21, 0.58, 1.22, 0.04, 0xDFCDA3)
                    for n in range(5):
                        d(
                            px,
                            1.32 + n * 0.105,
                            z + s * 5.24,
                            0.39 if n else 0.25,
                            0.022,
                            0.015,
                            iron,
                        )
                    d(px, 2.02, z + s * 5.24, 0.21, 0.23, 0.015, red)
            else:
                d(a, 1.76, z + s * 5.13, 1.43, 1.9, 0.15, blue)
                for k in range(7):
                    w = 1.19 - 0.14 * k
                    d(a, 2.27 - k * 0.15, z + s * 5.23, w, 0.15, 0.06, ochre)
                for k in sides:
                    d(
                        a + 0.17 * k,
                        1.99,
                        z + s * 5.29,
                        0.49,
                        0.11,
                        0.08,
                        iron,
                        q=roll(0.68 * k),
                    )
        for v in sides:
            # Painted gable truss.
            d(x + v * 6.08, 4.6, z + s * 1.67, 0.11, 0.14, 3.54, oak, q=lean(0.32 * s))
# Lantern standards on the diagonal corners of the square.
for i in sides:
    x, z = i * 21, -i * 11
    b(x, z, 0.29, 0.29, 3.91, 0, iron, "metal")
    b(x, z, 0.64, 0.64, 0.55, 0, trim, "wall")
    d(x, 3.85, z, 1.8, 0.14, 0.16, iron)
    d(x, 4.09, z, 0.27, 0.39, 0.27, ochre, shape="sphere")
    lamp(x - 0.74 * i, 3.59, z)
    d(x + 0.71 * i, 3.06, z, 0.64, 1.5, 0.1, blue if i == 1 else red)
    for k in range(3):
        d(x + 0.71 * i, 2.73 + k * 0.33, z, 0.26, 0.23, 0.12, trim, q=roll(P / 4))
# Braced loading doors on the barns, and whitewashed first-aid markings.
for idx in [0, 6, 4]:
    x, z, i, j = houses[idx]
    for s in sides:
        if idx == 4:
            for v in sides:
                d(x + 3.46 * v, 1.67, z + s * 5.13, 1.56, 1.56, 0.09, 0xD4E1D9)
                for w, h in [(1.2, 0.36), (0.36, 1.2)]:
                    d(x + 3.46 * v, 1.67, z + s * 5.19, w, h, 0.06, 0x30745A)
        else:
            for k in sides:
                d(
                    x + s * 6.14,
                    1.18,
                    z + k * 2.39,
                    0.18,
                    2.36,
                    1.72,
                    0x79553B,
                    tex="wood",
                )
                for t in sides:
                    d(
                        x + s * 6.26,
                        1.18 + t * 0.88,
                        z + k * 2.39,
                        0.08,
                        0.14,
                        1.76,
                        iron,
                    )
                d(
                    x + s * 6.28,
                    1.18,
                    z + k * 2.39,
                    0.09,
                    0.13,
                    2.31,
                    trim,
                    q=lean(k * 0.81),
                )

# The open centreline is deliberate. Even an overhead beam that crosses the
# start would become a walkable surface for surface_height() at spawn time.
for i in sides:
    for j in sides:
        name = {
            (-1, -1): "NORTHWEST PRESS",
            (-1, 1): "WEST ORCHARD",
            (1, -1): "EAST INFIRMARY",
            (1, 1): "SOUTHEAST YARD",
        }[i, j]
        ink = blue if i > 0 else 0x99512E
        # Traffic leaves in either direction at the dividing wall.
        d(i * 60.425, 2.1, j * 44, 0.09, 1.3, 6.6, 0x443423, tex="wood")
        sign(i * 60.49, 2.18, j * 44, i * P / 2, name, 3.8)
        m["signs"][-1].update(paper=ink, size=[4.2, 0.7])
        for side in sides:
            for n in sides:
                d(
                    i * 60.51,
                    2.12 + 0.17 * n,
                    j * 44 + side * 2.58,
                    0.1,
                    0.11,
                    0.63,
                    0xECC88B,
                    q=lean(n * side * 0.62),
                )
                m["decorations"][-1]["material"]["emissive"] = [0.74, 0.44, 0.13]
            d(i * 60.465, 0.58, j * 44 + side * 2, 0.1, 0.88, 3.88, ink)
            d(i * 60.44, 1.13, j * 44 + side * 2, 0.13, 0.09, 3.88, trim)
            d(i * 60.47, 2, j * 44 + side * 3.96, 0.14, 2.1, 0.14, iron)
            # Extend the inner jamb past the oblique slit from the opposite
            # bastion edge. The through opening remains 3.26 m wide.
            b(i * 65, j * 44 + side * 2.05, 1.25, 0.84, 4.2, 0, oak, "timber")
            d(i * 65, 4.23, j * 44 + side * 2.05, 1.42, 0.14, 0.96, iron)
            d(i * 65.67, 1.32, j * 44 + side * 2.25, 0.09, 2.42, 0.48, ink)
            for k in range(4):
                d(
                    i * 65.73,
                    0.54 + k * 0.51,
                    j * 44 + side * 2.25,
                    0.04,
                    0.16,
                    0.49,
                    0xF5C564,
                    q=lean(0.45),
                )
            d(i * 65.53, 3.36, j * 44 + side * 4, 0.09, 0.13, 3.7, trim)
            d(i * 65.53, 3.65, j * 44 + side * 4, 0.09, 0.35, 3.7, ink)
            # Old road edge stones and drainage grates.
            d(i * 67, 0.042, j * 44 + side * 1.72, 13, 0.065, 0.22, 0xC0AD8E)
            for k in range(7):
                d(
                    i * 62.7,
                    0.046,
                    j * 44 + side * (1.9 + k * 0.18),
                    0.9,
                    0.05,
                    0.1,
                    iron,
                )
        d(i * 69, 0.012, j * 44, 17.4, 0.024, 3.42, 0xD3C0A3, tex="paving")
        d(i * 62.2, 0.009, j * 44, 3.48, 0.018, 13.2, 0xD3BF9A, tex="track")
        b(i * 60, j * 44, 1.04, 9.5, 0.18, 3.2, trim, "threshold")
        for k in range(2):
            # Two waist-high gabions. The lath frames stay out of the doorway.
            u, v = i * 66.7, j * 44 + (2 * k - 1) * 3.35
            b(u, v, 1.45, 1.45, 1.13, 0, stone, "stone")
            for h in (0.18, 0.94):
                d(u, h, v, 1.49, 0.095, 1.49, iron)
        # Trim and caps turn the orchard screens into the edge of a farmyard.
        b(i * 54, j * 42.3, 0.62, 6.1, 0.13, 2.45, trim, "threshold")
        b(i * 54, j * 51.25, 0.62, 2.54, 0.13, 2.65, trim, "threshold")
        b(i * 69.25, j * 26.9, 3.05, 5.6, 0.24, 2.7, slate, "roof")
        for k in sides:
            d(
                i * 69.25,
                1.42,
                j * 26.9 + k * 2.68,
                1.75,
                2.7,
                0.12,
                0x9D8E75,
                tex="metal_shutter",
            )
            d(i * 69.25, 2.54, j * 26.9 + k * 2.75, 1.97, 0.18, 0.18, ink)
            d(
                i * 69.25 + k * 1.4,
                1.6,
                j * 26.9,
                0.12,
                0.87,
                2.55,
                0x574833,
                tex="planks",
            )
        for u, v, w, h, l in [(62, 29, 6.2, 2.9, 1.4), (61.6, 34, 4.65, 3.7, 1.3)]:
            for k in sides:
                d(i * u + k * w * 0.32, h / 2, j * v, 0.14, h + 0.02, l + 0.05, iron)
                d(i * u, h / 2 + k * h * 0.4, j * v, w + 0.04, 0.13, l + 0.06, oak)
            d(i * u, h + 0.1, j * v, w + 0.58, 0.2, l + 0.55, 0x514B44, tex="roof_tile")

        # Continue the chevrons around both bends, towards the village.
        for az, face, width in [(34.7, 1, 3.8), (51.64, -1, 3.0)]:
            d(i * 62, 1.66, j * az, width, 0.83, 0.08, ink)
            for k in (-1, 0, 1):
                for v in sides:
                    d(
                        i * (62 + k * 0.61),
                        1.66 + v * 0.15,
                        j * (az + 0.06 * face),
                        0.49,
                        0.12,
                        0.065,
                        0xFFDE9C,
                        q=roll(i * v * 0.72),
                    )
                    m["decorations"][-1]["material"]["emissive"] = [0.74, 0.44, 0.13]
        for v in sides:
            for k in range(3):
                d(
                    i * 62.25,
                    0.04,
                    j * (44 + v * (5.6 + k * 0.6)),
                    0.27,
                    0.045,
                    0.36,
                    0xE2C37F,
                )

# Paired return walls screen the sawmill and cider press approach from
# the far watchtower. Both outside exits remain open at the side of the yard.
for i in sides:
    b(58 * i, 22 * i, 10, 0.5, 2.86, 0, stone, "brick")
    b(57.72 * i, 24.61 * i, 0.5, 4.72, 2.86, 0, stone, "brick")
    d(58 * i, 2.89, 22 * i, 10.16, 0.14, 0.66, trim)
    d(57.72 * i, 2.89, 24.65 * i, 0.66, 0.14, 4.64, trim)
    for k in (-1, 0, 1):
        d((58 + 4.77 * k) * i, 1.42, 22 * i, 0.55, 2.84, 0.62, 0x897964)
    # Opposite fountain lamps replace the direct lights on the tall towers.
    lamp(0, 3.62, i * 1.83)
    m["lights"][-1].update(pos=xyz(0, 3.04, i * 2.39), intensity=355000, range=13)
    for j in sides:
        lamp(i * 60.78, 2.91, j * 44)
        d(i * 60.53, 3.12, j * 44, 0.53, 0.071, 0.084, iron)
        m["lights"][-1].update(
            pos=xyz(i * 61.48, 2.47, j * 44), intensity=129000, range=8
        )

# Bake before replacing the previous working layout.
out = root / "assets/maps/kestrel-pass.map.json"
out.parent.mkdir(exist_ok=True, parents=True)
with tempfile.TemporaryDirectory(dir=out.parent) as temp:
    trees = []
    m["visual_scene"] = build_art(Path(temp), trees)
    for x, y, z, scale, yaw in trees:
        width = scale * (1.22 + 0.36 * M.sin(yaw))
        m["models"].append(
            {
                "name": "distant_fir",
                "pos": xyz(x, y, z),
                "rot": rot(yaw),
                "scale": xyz(width, scale, width),
            }
        )
    path = Path(temp) / out.name
    path.write_text(json.dumps(m, separators=(",", ":")) + "\n")
    converter = sys.argv[1] if len(sys.argv) > 1 else "fc-map-convert"
    subprocess.run([converter, "--add-minimap", "--input", str(path)], check=True)
    (Path(temp) / m["visual_scene"]).replace(root / "assets" / m["visual_scene"])
    # Match the lobby’s compact package serialization.
    path.write_text(
        json.dumps(json.loads(path.read_text()), separators=(",", ":"), allow_nan=False)
    )
    path.replace(out)
