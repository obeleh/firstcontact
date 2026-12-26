"""Generate an original pinnate date leaf. Run with uv run --with pillow scripts/make-date-leaf.py."""
from random import Random
from math import sin, pi
from PIL import Image, ImageDraw

rng = Random(794)
img = Image.new("RGBA", (2048, 768), (158, 177, 108, 0))
draw = ImageDraw.Draw(img)
for side in (-1, 1):
    for i in range(63, -1, -1):
        t = (i + rng.uniform(-0.2, 0.2)) / 65
        x = 70 + 1900 * t
        length = (1 - t**3) * (.38 + .62 * sin(pi * t)**.65) * rng.uniform(.78, 1.05)
        dx = min(2045-x, 96 + 270 * length + rng.uniform(-65, 65))
        dy = side * 352 * length
        width = 13 + 13 * length
        curve = rng.uniform(-32, 30) * length
        def tip(u, offset):
            return (x + dx * (u + .12*sin(pi*u)) + offset, 384 + dy*u + curve*sin(pi*u))
        brightness = rng.uniform(.69, 1.03)
        base = rng.choice([(204, 219, 148), (198, 219, 154), (234, 213, 144)])
        for half in (-1, 1):
            tint = tuple(round(v * brightness * (1 if half == side else .73)) for v in base)
            draw.polygon([tip(j/6, 0) for j in range(7)] +
                         [tip(j/6, half*width*(1-(j/6)**2)) for j in range(5,-1,-1)], tint)
draw.polygon([(0,364),(2047,384),(0,404)], (166,158,88))
draw.polygon([(0,364),(2047,384),(0,380)], (224,218,156))
img.resize((1024,384),Image.Resampling.LANCZOS).save("assets/date-leaf.png")
