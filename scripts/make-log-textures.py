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
height *= 12.0
dx, dy = [(np.roll(height, 1, axis) - np.roll(height, -1, axis)) / 2 for axis in (1, 0)]
normals = np.stack((dx, -dy, np.ones_like(dx)), axis=2)
normals /= np.linalg.norm(normals, axis=2, keepdims=True)
Image.fromarray((127.5 + 127.5 * normals).astype("uint8")).save("assets/log-ends-normal.png")
print(len(cells), "billets")


# Coursed sandstone rubble for walls: one tile covers 2.0 m. Roughly
# squared stones of mixed size in uneven courses, their faces pitched and
# blotched with weathering, set in a recessed lime mortar.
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
rgb = np.empty((n, n, 3), np.float32)
rgb[:] = (128 + 10 * fine[:, :, None]) * np.array([1.0, 0.97, 0.9])
height = np.full((n, n), -0.6, np.float32) + 0.1 * fine
cnt = 0
rows = split_to(n, 10, 0.45)
for k in range(10):
    y0, y1 = rows[k], rows[k + 1]
    hgt = y1 - y0
    count = max(3, int(round(n / (hgt * rng.uniform(1.3, 1.9)))))
    cols = split_to(n, count, 0.5) + rng.uniform(0, n)
    for i in range(count):
        w = cols[i + 1] - cols[i]
        cx, cy = (cols[i] + w / 2) % n, (y0 + y1) / 2 + rng.uniform(-0.06, 0.06) * hgt
        hw, hh = w / 2 - rng.uniform(2.5, 6), hgt / 2 - rng.uniform(2.5, 6)
        dx, dy = wrap(X - cx), wrap(Y - cy)
        near = (np.abs(dx) < hw + 12) & (np.abs(dy) < hh + 12)
        dx, dy = dx[near], dy[near]
        ang = np.arctan2(dy / hh, dx / hw)
        wob = sum(rng.uniform(0, 0.035) * np.cos(m_ * ang + rng.uniform(0, 6.3)) for m_ in (2, 3, 5, 7))
        p_ = rng.uniform(3.0, 6.0)
        q = (np.abs(dx) / hw) ** p_ + (np.abs(dy) / hh) ** p_
        inside = (1 - q - wob) * min(hw, hh) * 0.5
        mask = inside > 0
        base = np.array(((184, 178, 164), (190, 178, 152), (176, 174, 164), (194, 176, 150),
                         (170, 166, 156), (198, 190, 172))[rng.integers(0, 6)], np.float32)
        base *= rng.uniform(0.84, 1.06)
        bl = blotch[near]
        shade_ = 1 + 0.1 * bl + 0.08 * fine[near] + rng.uniform(-0.03, 0.03)
        ao = 0.7 + 0.3 * np.clip(inside / 7.0, 0, 1)
        col = base[None, :] * (shade_ * ao)[:, None]
        h = 0.6 * np.clip(inside / 14.0, 0, 1) ** 0.6 + 0.12 * bl + 0.08 * fine[near]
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
# gathered lace curtain on a rod. Old crown glass throws a soft, uneven
# sky sheen, brightest at the top, and two glazing bars cross each pane.
from PIL import ImageDraw, ImageFilter  # noqa: E402

W_, H_ = 256, 512
tile = Image.new("RGB", (2 * W_, H_))
for variant in (0, 1):
    pane = np.zeros((H_, W_, 3), np.float32)
    yy, xx = np.indices((H_, W_)).astype(np.float32)
    pane[:] = np.array((38, 34, 34)) + 6 * rng.normal(size=(H_, W_, 1))
    if variant == 0:
        # Drapes gathered to each side, in soft vertical folds.
        for side in (0, 1):
            x_ = xx if side == 0 else W_ - 1 - xx
            reach = 34 + 26 * ((yy - 330) / 330) ** 2
            fold = 0.75 + 0.25 * np.cos(x_ * 0.32 + yy * 0.01)
            m = x_ < reach
            col = np.array((132, 112, 92)) * fold[..., None]
            pane[m] = col[m]
    else:
        # Lace on a rod across the lower two thirds: a pale net with a
        # scalloped hem and a faint pattern of sprigs.
        top = 170 + 6 * np.sin(xx * 0.2)
        m = yy > top
        lace = 150 + 30 * (np.sin(xx * 0.9) * np.sin(yy * 0.9) > 0.3) + 14 * np.cos(xx * 0.12)
        net = np.stack((lace, lace * 0.97, lace * 0.92), -1)
        pane[m] = 0.45 * pane[m] + 0.55 * net[m]
        hem = (yy > H_ - 40 + 10 * np.abs(np.sin(xx * 0.1))) & m
        pane[hem] *= 0.85
        pane[(np.abs(yy - top + 4) < 3)] = (90, 76, 60)  # the rod
    # Crown-glass sheen: sky light, strongest at the top, rippled.
    sheen = np.clip(1.0 - yy / H_ * 1.3, 0, 1) * (0.55 + 0.45 * np.sin(xx * 0.025 + yy * 0.012 + variant)) ** 2
    pane = pane * (1 - 0.45 * sheen[..., None]) + np.array((128, 160, 186)) * 0.45 * sheen[..., None]
    img = Image.fromarray(np.clip(pane, 0, 255).astype("uint8")).filter(ImageFilter.GaussianBlur(1.2))
    brush = ImageDraw.Draw(img)
    for y_ in (H_ // 3, 2 * H_ // 3):
        brush.rectangle((0, y_ - 6, W_ - 1, y_ + 6), "#7e7565")
        brush.rectangle((0, y_ - 5, W_ - 1, y_ + 2), "#e6decb")
    for inset, color in ((0, "#292522"), (7, "#9c8872"), (13, "#51473f")):
        brush.rectangle((inset, inset, W_ - 1 - inset, H_ - 1 - inset), outline=color, width=7)
    tile.paste(img, (variant * W_, 0))
tile.save("assets/casement.png")
