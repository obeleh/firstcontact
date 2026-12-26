#!/usr/bin/env python3
"""Original cutout sprays for Temple and Waldau. Run with uv run --with pillow scripts/make-garden-textures.py."""
from math import cos, sin, tau
from random import Random

from PIL import Image, ImageDraw

rng = Random(750)
rand = rng.uniform


def bloom(draw, x, y, radius, tint):
    phase = rand(0, tau)
    for k in range(5):
        a = phase + k * tau / 5
        u, v = x + radius * cos(a), y + radius * sin(a)
        r = radius * rand(0.7, 1)
        draw.ellipse((u-r, v-r, u+r, v+r), tuple(int(c * rand(0.86, 1)) for c in tint))
    draw.ellipse((x-1, y-1, x+1, y+1), (255, 204, 106))


def spray(hanging):
    im = Image.new("RGBA", (512, 512), (255, 219, 217, 0))
    draw = ImageDraw.Draw(im)
    for k in range(30):
        angle = k * 2.4
        reach = rand(0.36, 1)
        x = 256 + cos(angle) * reach * 181
        y = 256 + sin(angle) * reach * 155
        if hanging:
            y = rand(28, 455)
            x = 256 + cos(angle) * (210 - y * 0.35) * reach
        root = (256, 0 if hanging else 256)
        draw.line([root, ((x+256)/2, (y+root[1])/2-30), (x, y)], (105, 75, 58), 2)
        for j in range(50):
            u, v = rng.gauss(x, 23), rng.gauss(y, 19)
            if not (16 < u < 496 and 16 < v < 496):
                continue
            # Separate small racemes with daylight between the flowering twigs.
            u, v = x + (u - x) * 0.78, y + (v - y) * 0.75
            if j < 12:
                draw.ellipse((u-3, v-6, u+3, v+6), (126, 145, 83))
            else:
                value = int(rand(188, 245) + j / 5)
                bloom(draw, u, v, rand(2, 5 if hanging else 7), (value, value-11, value-5))
    im.save("assets/cherry-" + ("trail" if hanging else "spray") + ".png")


def geranium():
    im = Image.new("RGBA", (512, 256), (85, 109, 46, 0))
    draw = ImageDraw.Draw(im)
    for i in range(500):
        x, y = rand(22, 490), rand(85, 254)
        r = rand(7, 25)
        c = int(rand(60, 170) * (1.2 - y/510))
        draw.ellipse((x-r, y-r, x+r, y+r), (int(c*0.68), c, int(c*0.36)))
    for i in range(14):
        x, y = 30 + 34*i, rand(45, 154)
        draw.line((x, y, x + 12, 208), (56, 90, 36), 4)
        for j in range(23):
            bloom(draw, rng.gauss(x, 12), rng.gauss(y, 12), rand(3, 7), (rng.randrange(145, 256), 39, 43))
    im.save("assets/geranium.png")


spray(False)
spray(True)
geranium()


def reed_bed():
    """Blades in loose fans, with a bright fold along the sunward edge."""
    im = Image.new("RGBA", (512, 512), (85, 100, 50, 0))
    draw = ImageDraw.Draw(im)
    for k in range(50):
        base = rand(134, 380)
        bend = rand(-130, 130)
        length = rand(190, 476) - abs(bend)*0.55
        color = rng.choice([(104,125,66), (141,151,75), (170,156,83), (91,113,49)])
        last = (base, 512)
        for j in range(1, 25):
            t = j/24
            tip = (base + bend*t*t, 512 - t*length + abs(bend)*t**5)
            draw.line((last, tip), color, max(1, round(10-9*t)))
            draw.line((last, tip), tuple(c+24 for c in color), 2)
            last = tip
    im.save("assets/reed-bed.png")


reed_bed()
