"""Generate a tileable tangent-space ripple normal. Run with uv run --with pillow scripts/make-ripple-normals.py."""
from math import cos, sin, sqrt, tau
from random import Random

from PIL import Image

n = 512
rng = Random(734)
pixels = []
for j in range(n):
    v = tau * j / n
    for i in range(n):
        u = tau * i / n
        phase = 17*v + 2*sin(2*u + sin(3*v)) + 0.6*cos(5*u - v) + 0.35*sin(8*u + 3*v)
        strength = 0.29 + 0.12*cos(u + v) + 0.08*sin(u - 2*v)
        slope = (sin(phase) + 0.5*sin(2*phase)) * strength
        x = slope * 0.21*cos(2*u) + rng.uniform(-0.08, 0.08)
        y = slope + rng.uniform(-0.08, 0.08)
        scale = 127 / sqrt(1 + x*x + y*y)
        pixels.append((round(128+x*scale), round(128+y*scale), round(128+scale)))
image = Image.new("RGB", (n, n))
image.putdata(pixels)
image.save("assets/dune-normal.png")

# Intersect two wave trains. Integer frequencies match across all four edges.
pixels = []
for j in range(n):
    v = tau * j / n
    for i in range(n):
        u = tau * i / n
        swell = sin(9*v + 3*u + sin(3*u + v))
        chop = sin(23*v - 6*u + 2*cos(5*u + 2*v))
        x = 0.06*swell - 0.04*chop + 0.04*cos(8*u - 3*v)
        y = 0.18*swell + 0.16*chop + 0.06*cos(47*v + 11*u)
        scale = 127 / sqrt(1 + x*x + y*y)
        pixels.append((round(128+x*scale), round(128+y*scale), round(128+scale)))
image.putdata(pixels)
image.save("assets/pool-normal.png")
