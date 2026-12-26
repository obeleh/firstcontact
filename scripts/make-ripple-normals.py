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
# Random phases and directions prevent aligned bands at grazing angles.
waves = [(rng.randint(-22, 22), rng.randint(4, 33), rng.random()*tau,
          rng.uniform(.023, .06)) for _ in range(18)]
pixels = []
for j in range(n):
    v = tau * j / n
    for i in range(n):
        u = tau * i / n
        x = y = 0.
        for a,b,phase,strength in waves:
            slope = strength * sin(a*u + b*v + phase) / sqrt(a*a+b*b)
            x += a*slope
            y += b*slope
        scale = 127 / sqrt(1 + x*x + y*y)
        pixels.append((round(128+x*scale), round(128+y*scale), round(128+scale)))
image.putdata(pixels)
image.save("assets/pool-normal.png")
