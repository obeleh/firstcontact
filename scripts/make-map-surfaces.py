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

# Wrap one cedar trunk around each post. Smooth fields break up the
# vertical fibres with silvered patches, old knots and rain-darkened checks.
def weather(cols, rows):
    grid = rng.normal(size=(rows, cols))
    def blend(field, t, axis):
        i = np.floor(t).astype(int)
        f = t - i
        return np.take(field, i, axis, mode="wrap") * (1-f) + np.take(field, i+1, axis, mode="wrap") * f
    return blend(blend(grid, x[0]*cols, 1).T, y[:, 0]*rows, 1).T


warp = weather(14, 6)
bend = x + .008 * warp + .002 * weather(40, 17)
stain = weather(8, 4) + .42 * weather(26, 13) + .16 * grain
shade = 182 + 12 * weather(53, 6) + 10 * stain + 8 * grain
for i in range(7):
    dx = (x - rng.random() + .5) % 1 - .5
    dy = (y - rng.random() + .5) % 1 - .5
    distance = np.hypot(dx, dy * 1.24) / rng.uniform(.013, .034)
    bend += dx * np.exp(-distance) * 1.8
    shade -= (78 + 20 * np.sin(15 * distance)) * np.exp(-distance**2)

shade += 7 * np.sin(2*np.pi*bend*82) + 5 * np.sin(2*np.pi*bend*163)
for k in range(48):
    distance = np.abs((bend - rng.random() + .5) % 1 - .5)
    shade -= 86*np.exp(-distance*430) * np.maximum(0, np.cos(2*np.pi*(y+rng.random())))
rgb = shade[:, :, None] * [1., .86, .73]
# The splash zone creeps up in islands, breaking the straight water line.
# Cylinder UVs start at the foot of the post.
moss = np.clip((.15 - y) * 5 + .32 * stain, 0, 1)[:, :, None]
rgb *= 1 - moss * [.49, .24, .52]
Image.fromarray(np.clip(rgb, 0, 255).astype('uint8')).save('assets/cedar-post.png')
