"""Generate seamless clay pantiles, their normals and vertical cedar grain.
Run from the root with uv run --no-project --with numpy --with pillow scripts/make-map-surfaces.py
"""
import numpy as np
from PIL import Image

rng = np.random.default_rng(748)
n = 512
y, x = np.indices((n, n)) / n
grain = rng.normal(size=(n, n))
# Eight interlocking rolls across five overlapping courses per 1.6 m.
u = x * 8
v = y * 5 + .042 * np.cos(u * np.pi * 2)
s, t = u % 1, v % 1
tint = rng.uniform(.84, 1.08, (5, 8))[np.floor(v).astype(int) % 5, u.astype(int)]
roll = (.5 + .5 * np.cos((s - .16) * np.pi * 2)) ** 2
joint = np.exp(-((s - .29) / .025) ** 2)
lip = np.minimum(t * 19, 1.)
height = 6 * roll + t * 5 - 1.8 * joint + .09 * grain
shade = (168 + 34 * roll + 19 * t - 55 * joint + 7 * grain) * tint * (.48 + .52 * lip)
rgb = shade[:, :, None] * [1.0, .975, .94]
Image.fromarray(np.clip(rgb, 0, 255).astype('uint8')).save('assets/pantile.png')
dx, dy = [(np.roll(height, 1, axis) - np.roll(height, -1, axis)) / 2 for axis in (1, 0)]
normals = np.stack((dx, -dy, np.ones_like(dx)), axis=2)
normals /= np.linalg.norm(normals, axis=2, keepdims=True)
Image.fromarray((127.5 + 127.5 * normals).astype('uint8')).save('assets/pantile-normal.png')

# Growth rings wandering round the circumference of a single cedar post.
# Vertical streaks of rain and checking at different frequencies.
bend = x + .008 * np.sin(2*np.pi*(3*x + y)) + .003 * np.sin(2*np.pi*(8*x - 2*y))
rings = np.sin(2*np.pi*(bend*40 + .26*np.sin(2*np.pi*bend*17)))
fibre = np.sin(2*np.pi*(bend*113 + y))
shade = 182 + 13*rings + 8*fibre + 19*np.cos(2*np.pi*(bend*7 + y)) + grain * 6
for k in range(35):
    distance = np.abs((bend - rng.random() + .5) % 1 - .5)
    shade -= 58*np.exp(-distance*450) * np.maximum(0, np.cos(2*np.pi*(y+rng.random())))
rgb = shade[:, :, None] * [1., .86, .71]
Image.fromarray(np.clip(rgb, 0, 255).astype('uint8')).save('assets/cedar-post.png')
