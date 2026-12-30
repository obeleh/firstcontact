"""Paint the seamless face of a stack of split firewood and its normals.
Run from the root with uv run --no-project --with numpy --with pillow scripts/make-log-textures.py

One tile covers 1.2 m of stack face, in courses of billets that settle
unevenly on the course below. Rounds, halves and wedge-split billets
show sawn growth rings, drying checks running out from the pith and,
on the log's outside, a ring of bark. Dark gaps lie between them.
"""
import numpy as np
from PIL import Image

rng = np.random.default_rng(1871)
n = 1024
TILE = 1.2  # metres per tile
px = n / TILE
Y, X = np.indices((n, n)).astype(np.float32)
grain = rng.normal(size=(n, n)).astype(np.float32)


def wrap(d):
    return (d + n / 2) % n - n / 2


def split_to(total, count, spread):
    parts = rng.uniform(1 - spread, 1 + spread, count)
    return np.cumsum(np.concatenate(([0.0], parts / parts.sum() * total)))


# Courses with their billets: (centre x, centre y, half width, half height).
cells = []
rows = split_to(n, 7, 0.25)
for k in range(7):
    y0, y1 = rows[k], rows[k + 1]
    hgt = y1 - y0
    count = max(3, int(round(n / hgt)))
    cols = split_to(n, count, 0.35) + rng.uniform(0, n)
    for i in range(count):
        w = cols[i + 1] - cols[i]
        sag = rng.uniform(-0.12, 0.12) * hgt
        hh = hgt * rng.uniform(0.94, 1.06) / 2
        cells.append(((cols[i] + w / 2) % n, (y0 + y1) / 2 + sag, w * rng.uniform(0.95, 1.06) / 2, hh, 1.0))
# A second layer half a billet behind, seen dim through the gaps.
for k in range(7):
    y0, y1 = rows[k], rows[k + 1]
    hgt = y1 - y0
    count = max(3, int(round(n / hgt)))
    cols = split_to(n, count, 0.3) + rng.uniform(0, n)
    for i in range(count):
        w = cols[i + 1] - cols[i]
        cells.insert(0, ((cols[i] + w / 2) % n, y1, w / 2, hgt / 2, 0.32))

rgb = np.empty((n, n, 3), np.float32)
rgb[:] = (26 + 9 * grain[:, :, None]) * np.array([1.0, 0.82, 0.64])
height = np.full((n, n), -1.0, np.float32)
for cx, cy, hw, hh, lit in cells:
    dx, dy = wrap(X - cx), wrap(Y - cy)
    near = (np.abs(dx) < hw + 2) & (np.abs(dy) < hh + 2)
    dx, dy = dx[near], dy[near]
    r = min(hw, hh)
    # The log's outline: a soft squircle filling its cell.
    q = (np.abs(dx) / hw) ** 2.2 + (np.abs(dy) / hh) ** 2.2
    outline = (1 - q) * r * 0.5
    kind = rng.choice(("round", "half", "wedge", "quarter"), p=(0.24, 0.28, 0.3, 0.18))
    t = rng.uniform(0, 2 * np.pi)
    cuts = []
    if kind == "round":
        pith = np.array((0.0, 0.0)) + rng.normal(0, 0.08 * r, 2)
    elif kind == "half":
        o = 0.5 * r
        cuts = [(np.cos(t), np.sin(t), -o)]
        pith = -o * np.array((np.cos(t), np.sin(t)))
    else:
        span = (rng.uniform(0.5, 0.75) if kind == "wedge" else 0.6) * np.pi
        apex = -1.25 * r * np.array((np.cos(t), np.sin(t)))
        pith = apex
        for a in (t + span / 2 - np.pi / 2, t - span / 2 + np.pi / 2):
            cuts.append((np.cos(a), np.sin(a), np.cos(a) * apex[0] + np.sin(a) * apex[1]))
    ex, ey = dx - pith[0], dy - pith[1]
    dist = np.hypot(ex, ey)
    split = np.full_like(dx, 1e9)
    for a, b, off in cuts:
        split = np.minimum(split, a * dx + b * dy - off)
    inside = np.minimum(outline, split)
    mask = inside > 0
    if not mask.any():
        continue
    fresh = rng.random() < 0.6
    base = np.array((222, 184, 128)) if fresh else np.array((170, 150, 124))
    base = base * rng.uniform(0.8, 1.08) * rng.uniform(0.98, 1.02, 3)
    ring = rng.uniform(2.6, 5.0)
    rings = 0.05 * np.sin(2 * np.pi * dist / ring) + 0.03 * np.sin(2 * np.pi * dist / (ring * 2.9))
    heart = 1 - (0.16 if fresh else 0.06) * np.exp(-(dist / (r * 0.5)) ** 2)
    shade = (1 + rings) * heart * (1 + 0.05 * grain[near])
    ang = np.arctan2(ey, ex)
    for _ in range(rng.integers(1, 5)):
        a0 = rng.uniform(-np.pi, np.pi)
        da = np.abs((ang - a0 + np.pi) % (2 * np.pi) - np.pi) * dist
        reach = rng.uniform(0.4, 1.1) * r
        shade *= 1 - 0.45 * np.exp(-(da / 1.2) ** 2) * (dist < reach)
    # Grey weathering creeps in from the rim of old billets.
    if not fresh:
        shade *= 1 - 0.12 * np.exp(-inside / 8)
    col = base[None, :] * shade[:, None]
    bark_w = rng.uniform(4, 10)
    bark = (outline < bark_w) & (split > 2.0)
    bc = np.array((72, 58, 44)) * rng.uniform(0.7, 1.15) * (1 + 0.18 * grain[near])[:, None]
    col = np.where(bark[:, None], bc, col)
    col = col * (0.5 + 0.5 * np.clip(inside / 5.0, 0, 1))[:, None] * lit
    proud = rng.uniform(0.3, 1.0) if lit == 1.0 else -0.6
    h = proud * np.clip(inside / 7.0, 0, 1) + 0.03 * rings - 0.3 * (shade < 0.55)
    sub = rgb[near]
    sub[mask] = col[mask]
    rgb[near] = sub
    hs = height[near]
    hs[mask] = np.maximum(hs[mask], h[mask])
    height[near] = hs

Image.fromarray(np.clip(rgb, 0, 255).astype("uint8")).save("assets/log-ends.png")
# Parallax depth (#943): white is deepest, the gaps between billets and the
# dim second layer; the proud faces are darkest. Stretched to the full range.
deep = height.max() - height
Image.fromarray(np.round(255 * deep / deep.max()).astype("uint8")).save("assets/log-ends-depth.png")
height *= 12.0
dx, dy = [(np.roll(height, 1, axis) - np.roll(height, -1, axis)) / 2 for axis in (1, 0)]
normals = np.stack((dx, -dy, np.ones_like(dx)), axis=2)
normals /= np.linalg.norm(normals, axis=2, keepdims=True)
Image.fromarray((127.5 + 127.5 * normals).astype("uint8")).save("assets/log-ends-normal.png")
print(len(cells), "billets")


# Squared, coursed sandstone rubble for walls: one tile covers 1.5 m in
# eleven courses of uneven height, so a stone is 12-38 cm long and
# 7-20 cm high (the round-cornered half-metre cobbles of the first wall
# read as paving stood on end). Each stone is a hammer-dressed block with
# crisp arrises and a pitched, pocked face, a little proud or sunk against
# its neighbours, weathered to its own shade of buff, grey-green or rust,
# set in a recessed, gritty lime mortar.
def noise(cells_):
    g = rng.normal(size=(cells_, cells_))
    t = np.arange(n) * cells_ / n
    i = np.floor(t).astype(int)
    fr = t - i
    fr = fr * fr * (3 - 2 * fr)
    a = g[:, i] * (1 - fr) + g[:, (i + 1) % cells_] * fr
    return (a[i, :] * (1 - fr)[:, None] + a[(i + 1) % cells_, :] * fr[:, None]).astype(np.float32)


blotch = noise(6) + 0.5 * noise(17) + 0.25 * noise(53)
fine = noise(160) * 0.6 + grain * 0.4
pock = noise(320) * 0.7 + noise(90) * 0.3
rgb = np.empty((n, n, 3), np.float32)
rgb[:] = (112 + 14 * fine[:, :, None] + 6 * blotch[:, :, None]) * np.array([1.0, 0.97, 0.9])
height = np.full((n, n), -0.75, np.float32) + 0.12 * fine
cnt = 0
COURSES = 11
rows = split_to(n, COURSES, 0.5)
for k in range(COURSES):
    y0, y1 = rows[k], rows[k + 1]
    hgt = y1 - y0
    count = max(3, int(round(n / (hgt * rng.uniform(1.3, 2.4)))))
    cols = split_to(n, count, 0.75) + rng.uniform(0, n)
    for i in range(count):
        w = cols[i + 1] - cols[i]
        cx, cy = (cols[i] + w / 2) % n, (y0 + y1) / 2 + rng.uniform(-0.04, 0.04) * hgt
        hw, hh = w / 2 - rng.uniform(3.0, 5.5), hgt / 2 - rng.uniform(3.0, 5.5)
        dx, dy = wrap(X - cx), wrap(Y - cy)
        near = (np.abs(dx) < hw + 10) & (np.abs(dy) < hh + 10)
        dx, dy = dx[near], dy[near]
        # A block a degree or two off square, its corners knocked off.
        tilt = rng.uniform(-0.03, 0.03)
        dx, dy = dx + tilt * dy, dy - tilt * dx
        ang = np.arctan2(dy / hh, dx / hw)
        wob = sum(rng.uniform(0, 0.022) * np.cos(m_ * ang + rng.uniform(0, 6.3)) for m_ in (3, 7, 13, 23))
        p_ = rng.uniform(6.0, 10.0)
        q = (np.abs(dx) / hw) ** p_ + (np.abs(dy) / hh) ** p_
        inside = (1 - q - wob) * min(hw, hh) * 0.5
        mask = inside > 0
        base = np.array(((184, 176, 160), (176, 174, 164), (190, 178, 158), (170, 168, 158),
                         (182, 168, 148), (192, 186, 172), (164, 162, 150))[rng.integers(0, 7)], np.float32)
        base *= rng.uniform(0.8, 1.06)
        bl = blotch[near]
        pk = pock[near]
        proud = rng.uniform(-0.12, 0.12)
        # The face pitched with the hammer: a soft swell, pocks, a lit top arris.
        swell = 0.06 * np.cos(dx / hw * 1.4) * np.cos(dy / hh * 1.4)
        shade_ = 1 + 0.09 * bl + 0.1 * fine[near] + 0.08 * pk + proud * 0.5 + rng.uniform(-0.03, 0.03)
        edge = np.clip(inside / 4.0, 0, 1)
        ao = 0.74 + 0.26 * edge
        top = (dy < -hh * 0.75) & (inside < 6)
        col = base[None, :] * (shade_ * ao)[:, None]
        col[top] *= 1.12
        h = 0.62 * edge ** 0.5 + swell + 0.1 * bl + 0.08 * pk + proud
        sub = rgb[near]
        sub[mask] = col[mask]
        rgb[near] = sub
        hs = height[near]
        hs[mask] = np.maximum(hs[mask], h[mask])
        height[near] = hs
        cnt += 1
Image.fromarray(np.clip(rgb, 0, 255).astype("uint8")).save("assets/rubble.png")
height *= 9.0
dx, dy = [(np.roll(height, 1, axis) - np.roll(height, -1, axis)) / 2 for axis in (1, 0)]
normals = np.stack((dx, -dy, np.ones_like(dx)), axis=2)
normals /= np.linalg.norm(normals, axis=2, keepdims=True)
Image.fromarray((127.5 + 127.5 * normals).astype("uint8")).save("assets/rubble-normal.png")
print(cnt, "stones")


# Closed casements, two to a tile (a window shows one half, picked by the
# sign of its texture repeats): drapes pulled back from a dim room, and a
# gathered lace curtain on a rod. The tile is the whole window, frame and
# all, so one box draws it: a lead-white frame with a heavier sill rail,
# worn to the grain at the corners, a mullion and transom cross and thin
# glazing bars. Old crown glass mirrors the sky in its upper lights and the
# far side of the street, darker, in the lower ones, each pane a little
# out of plane, so neighbours never shine alike. (Tinted by the frame paint.)
from PIL import ImageFilter  # noqa: E402

W_, H_ = 256, 512
tile = np.zeros((H_, 2 * W_, 3), np.float32)
yy, xx = np.indices((H_, W_)).astype(np.float32)
FL, FT, FB, BAR = 24, 26, 38, 13  # frame side, head and sill widths; mullion and transom
TR = int(H_ * 0.34)  # the transom
for variant in (0, 1):
    pane = np.zeros((H_, W_, 3), np.float32)
    pane[:] = np.array((30, 28, 28)) + 5 * rng.normal(size=(H_, W_, 1))
    if variant == 0:
        # Drapes gathered to each side, in soft vertical folds.
        for side in (0, 1):
            x_ = xx - FL if side == 0 else W_ - FL - 1 - xx
            reach = 30 + 22 * ((yy - 330) / 330) ** 2
            fold = 0.7 + 0.3 * np.cos(x_ * 0.32 + yy * 0.01)
            m = (x_ < reach) & (x_ > -4)
            col = np.array((150, 122, 96)) * fold[..., None]
            pane[m] = col[m]
    else:
        # Lace on a rod across the lower lights: a pale net, scalloped hem.
        top = TR + 40 + 6 * np.sin(xx * 0.2)
        m = yy > top
        lace = 165 + 30 * (np.sin(xx * 0.9) * np.sin(yy * 0.9) > 0.3) + 14 * np.cos(xx * 0.12)
        net = np.stack((lace, lace * 0.97, lace * 0.92), -1)
        pane[m] = 0.35 * pane[m] + 0.65 * net[m]
        hem = (yy > H_ - FB - 34 + 10 * np.abs(np.sin(xx * 0.1))) & m
        pane[hem] *= 0.82
    # The reflection: sky in the upper lights, the far side of the street
    # (a broken roofline) below, and a soft raking streak across them all.
    roof = 0.55 * H_ + 22 * np.sin(xx * 0.05 + variant * 2) + 10 * np.sin(xx * 0.17)
    sky = np.clip(1.0 - (yy - FT) / (roof - FT + 1), 0, 1) ** 0.7
    streak = np.exp(-((xx * 0.8 - yy * 0.45 + 40 + 90 * variant) % 230 - 115) ** 2 / 900.0)
    refl = (np.array((176, 196, 214)) * (0.35 + 0.65 * sky)[..., None]
            + np.array((60, 62, 66)) * (1 - sky)[..., None])
    k = (0.42 + 0.32 * sky + 0.25 * streak)[..., None]
    # Each light is glazed on its own, tilted a hair: its sheen shifts.
    for (x0, x1) in ((FL, W_ // 2), (W_ // 2, W_ - FL)):
        for (y0, y1) in ((FT, TR), (TR, H_ - FB)):
            m = (xx >= x0) & (xx < x1) & (yy >= y0) & (yy < y1)
            k[m] *= rng.uniform(0.8, 1.15)
    pane = pane * (1 - k) + refl * k
    img = Image.fromarray(np.clip(pane, 0, 255).astype("uint8")).filter(ImageFilter.GaussianBlur(1.0))
    pane = np.asarray(img).astype(np.float32)
    # The joinery: lead white, chalky, the grain raised where it has worn.
    paint = (226 + 7 * rng.normal(size=(H_, W_)) + 3 * np.sin(yy * 0.9 + 3 * np.sin(xx * 0.05)))
    wood = np.stack((paint, paint * 0.985, paint * 0.95), -1)
    frame = (xx < FL) | (xx >= W_ - FL) | (yy < FT) | (yy >= H_ - FB)
    frame |= (np.abs(xx - W_ / 2) < BAR / 2) | (np.abs(yy - TR) < BAR / 2)
    lower = (yy > TR) & (yy < H_ - FB)
    upper = (yy > FT) & (yy < TR)
    for yb in (TR + (H_ - FB - TR) / 3, TR + 2 * (H_ - FB - TR) / 3):
        frame |= lower & (np.abs(yy - yb) < 3)
    frame |= upper & (np.abs(yy - (FT + TR) / 2) < 3)
    for xb in (FL + (W_ / 2 - FL) / 2, W_ - FL - (W_ / 2 - FL) / 2):
        frame |= (lower | upper) & (np.abs(xx - xb) < 2.5)
    pane[frame] = wood[frame]
    # A grey putty and shadow line inside each light, deepest under the head.
    glass = ~frame
    for dy_, dx_, kk in ((1, 0, 0.55), (2, 0, 0.7), (3, 0, 0.82), (0, 1, 0.7), (0, 2, 0.85)):
        edge = glass & np.roll(frame, dy_, 0) & np.roll(frame, dx_, 1) if dx_ and dy_ else \
            glass & (np.roll(frame, dy_, 0) if dy_ else np.roll(frame, dx_, 1))
        pane[edge] *= kk
    # The outer arris of the frame catches the light; the sill rail is
    # weathered grey along its top where rain stands on it.
    pane[(yy < 3) | (xx < 3)] *= 1.04
    pane[(xx >= W_ - 3)] *= 0.8
    pane[(yy >= H_ - 3)] *= 0.75
    sill = (yy >= H_ - FB) & (yy < H_ - FB + 6)
    pane[sill] *= 0.78
    pane[(yy >= H_ - FB + 6)] *= (0.92 + 0.08 * rng.random((H_, W_)))[(yy >= H_ - FB + 6)][:, None]
    tile[:, variant * W_:(variant + 1) * W_] = pane
Image.fromarray(np.clip(tile, 0, 255).astype("uint8")).save("assets/casement.png")
