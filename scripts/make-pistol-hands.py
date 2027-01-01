"""Shapes the field gloves round the M18: assets/kit/hands-pistol.glb.

Bends the firing glove of hands-view.glb (and its mirror image for the
support hand) along new finger lines. The file has meshes only: the game
draws them with the materials of hands-view.glb.

    python scripts/make-pistol-hands.py      # needs numpy and scipy
"""
import json, struct, sys
from pathlib import Path
import numpy as np
from scipy.interpolate import PchipInterpolator

KIT = Path(sys.argv[1]) if len(sys.argv) > 1 else Path(__file__).resolve().parent.parent / "assets/kit"
OUT = Path(sys.argv[2]) if len(sys.argv) > 2 else KIT / "hands-pistol.glb"
TYPES = {5126: np.float32, 5123: np.uint16, 5125: np.uint32, 5121: np.uint8}
WIDTH = {"SCALAR": 1, "VEC2": 2, "VEC3": 3, "VEC4": 4}


def load(path):
    raw = path.read_bytes()
    size = struct.unpack("<I", raw[12:16])[0]
    return json.loads(raw[20 : 20 + size]), raw[28 + size :]


def read(doc, data, index):
    a = doc["accessors"][index]
    view = doc["bufferViews"][a["bufferView"]]
    kind, n = TYPES[a["componentType"]], WIDTH[a["type"]]
    step = view.get("byteStride") or n * np.dtype(kind).itemsize
    start = view.get("byteOffset", 0) + a.get("byteOffset", 0)
    strides = (step, np.dtype(kind).itemsize)
    return np.ndarray((a["count"], n), kind, data, start, strides).copy()


def line(points, count=160):
    """A smooth line through `points`, evenly spaced, with its directions."""
    p = np.array(points, float)
    s = np.r_[0, np.cumsum(np.linalg.norm(np.diff(p, axis=0), axis=1))]
    fine = PchipInterpolator(s, p)(np.linspace(0, s[-1], 1200))
    d = np.r_[0, np.cumsum(np.linalg.norm(np.diff(fine, axis=0), axis=1))]
    at = np.linspace(0, d[-1], count)
    out = np.stack([np.interp(at, d, fine[:, k]) for k in range(3)], 1)
    way = np.gradient(out, axis=0)
    return out, way / np.linalg.norm(way, axis=1, keepdims=True)


def turn(a, b):
    """The smallest rotations that take directions `a` to `b`."""
    v, c = np.cross(a, b), np.sum(a * b, 1)
    k = np.zeros((len(a), 3, 3))
    k[:, 0, 1], k[:, 0, 2], k[:, 1, 2] = -v[:, 2], v[:, 1], -v[:, 0]
    k -= k.transpose(0, 2, 1)
    return np.eye(3) + k + k @ k / (1 + np.maximum(c, -0.95))[:, None, None]


def smooth(x):
    x = np.clip(x, 0, 1)
    return x * x * (3 - 2 * x)


def bend(part, old, new, member=1.0, reach=(1.9, 3.0)):
    """Moves the vertices round the line `old` to lie round `new`, in cm."""
    (o, od), (n, nd) = line(old), line(new)
    p = part["POSITION"]
    gap = np.linalg.norm(p[:, None] - o[None], axis=2)
    i = gap.argmin(1)
    weight = smooth((reach[1] - gap.min(1)) / (reach[1] - reach[0])) * member
    weight *= smooth(i / 24)
    r = turn(od, nd)[i]
    moved = n[i] + np.einsum("nij,nj->ni", r, p - o[i])
    w = weight[:, None]
    part["POSITION"] = p + (moved - p) * w
    for key in ("NORMAL", "TANGENT"):
        v = part[key][:, :3]
        v = v + (np.einsum("nij,nj->ni", r, v) - v) * w
        part[key][:, :3] = v / np.maximum(np.linalg.norm(v, axis=1, keepdims=True), 1e-9)


# The firing glove's fingers, index first: each centre line's height.
ROWS = (1.65, -0.65, -2.85, -5.1)


def curl(y, d=0.0):
    """The line a finger follows now, knuckle to tip."""
    return [(4.6, y, 2.6), (4.2, y, 0.4), (3.3, y, -2.4), (1.2, y, -3.9 - d), (-1.2, y, -3.9 - d), (-2.8, y, -2.6), (-3.1, y, -1.0)]


THUMB = [(4.6, -0.6, 5.4), (2.4, 0.2, 4.3), (0.2, 0.6, 4.1), (-1.8, 0.9, 4.0), (-3.0, 1.1, 2.9), (-3.2, 1.15, 1.0)]


def hand(parts, fingers, thumb):
    parts = [{k: v.copy() for k, v in part.items()} for part in parts]
    for part, name in zip(parts, ("twill", "padding", "fingers")):
        if name == "twill":
            bend(part, THUMB, thumb)
        else:
            # Each vertex follows the one finger it started on.
            mine = np.abs(part["POSITION"][:, 1:2] - np.array(ROWS)).argmin(1)
            for i, (y, way) in enumerate(zip(ROWS, fingers)):
                bend(part, curl(y), way, (mine == i).astype(float), (2.6, 3.4))
    return parts


def mirrored(parts):
    out = []
    for part in parts:
        part = {k: v.copy() for k, v in part.items()}
        for key in ("POSITION", "NORMAL", "TANGENT"):
            part[key][:, 0] *= -1
        part["TANGENT"][:, 3] *= -1
        part["INDEX"] = part["INDEX"].reshape(-1, 3)[:, ::-1].reshape(-1, 1)
        out.append(part)
    return out


def flip(points):
    return [(-x, y, z) for x, y, z in points]


def frame(yaw, pitch):
    cy, sy, cp, sp = np.cos(yaw), np.sin(yaw), np.cos(pitch), np.sin(pitch)
    return np.array([[cy, 0, sy], [0, 1, 0], [-sy, 0, cy]]) @ np.array([[1, 0, 0], [0, cp, -sp], [0, sp, cp]])


def placed(parts, move, turned):
    for part in parts:
        part["POSITION"] = part["POSITION"] @ turned.T + np.array(move)
        for key in ("NORMAL", "TANGENT"):
            part[key][:, :3] = part[key][:, :3] @ turned.T
    return parts


def firing(glove):
    # The index finger on the trigger; the others under the guard.
    index = [(4.6, 1.65, 2.6), (4.5, 1.6, 0.4), (4.3, 1.4, -2.4), (3.1, 1.2, -4.9), (1.3, 1.1, -5.9), (0.2, 1.1, -5.9), (-0.9, 1.1, -5.7)]
    grip = []
    for y, low in zip(ROWS[1:], (-1.95, -3.85, -5.6)):
        mid = (y + low) / 2
        grip.append([(4.6, y, 2.6), (4.1, mid, 0.4), (3.1, low, -1.9), (1.2, low, -3.05), (-1.1, low, -3.05), (-2.6, low, -2.0), (-2.75, low, -0.5)])
    # The web sits high on the back of the grip, the thumb along the frame.
    thumb = [(4.6, -0.6, 5.4), (2.5, 0.5, 4.6), (0.4, 1.5, 4.4), (-1.7, 1.9, 3.6), (-2.65, 2.0, 1.6), (-2.7, 2.1, -1.2)]
    return hand(glove, [index, *grip], thumb)


def support(glove):
    # The palm fills the left side of the grip, its heel against the other's.
    move, turned = np.array([-2.0, -2.9, -1.5]), frame(0.34, -0.1)

    def own(points):
        """Points round the gun, in the frame of the unmirrored glove."""
        return flip(((np.array(points, float) - move) @ turned).tolist())

    reach = []
    # Fingers over the firing hand's, below the trigger guard.
    for y, low in zip(ROWS, (-2.2, -4.15, -6.0, -7.7)):
        over = [(-4.4, low, -3.9), (-2.0, low, -5.3), (1.2, low, -5.35), (3.9, low, -4.3), (5.3, low, -2.4)]
        reach.append([(4.6, y, 2.6), (4.5, y, 0.6), *own(over)])
    # The thumb points ahead, under the other.
    ahead = own([(-4.5, -0.9, 1.6), (-4.1, -0.1, -0.6), (-3.7, 0.1, -3.0), (-3.3, 0.2, -5.4)])
    thumb = [(4.6, -0.6, 5.4), (4.0, 0.5, 4.3), *ahead]
    return placed(mirrored(hand(glove, reach, thumb)), move, turned)


def magazine(glove):
    """The mirrored fist, closed on a magazine."""
    shut = []
    for y in ROWS:
        shut.append([(4.6, y, 2.6), (3.9, y, 0.4), (2.9, y, -2.0), (1.0, y, -3.1), (-1.0, y, -3.1), (-2.3, y, -2.1), (-2.5, y, -0.7)])
    # The thumb already closes round this much.
    return placed(mirrored(hand(glove, shut, THUMB)), (0.0, 0.0, 0.0), np.eye(3))


def main():
    doc, data = load(KIT / "hands-view.glb")
    glove = []
    for name in ("Ranger green twill and suede thumb", "Dorsal padding", "Wrapped finger panels"):
        mesh = next(m for m in doc["meshes"] if m["name"] == name)
        p = mesh["primitives"][0]
        part = {k: read(doc, data, i) for k, i in p["attributes"].items()}
        part = {k: v.astype(float) if k in ("POSITION", "NORMAL", "TANGENT") else v for k, v in part.items()}
        part["POSITION"] *= 100
        part["INDEX"] = read(doc, data, p["indices"])
        glove.append(part)
    blob, views, accessors = bytearray(), [], []

    def put(array, target, box=False):
        array = np.ascontiguousarray(array)
        blob.extend(b"\0" * (-len(blob) % 4))
        views.append({"buffer": 0, "byteOffset": len(blob), "byteLength": array.nbytes, "target": target})
        code = next(c for c, t in TYPES.items() if t == array.dtype.type)
        kind = next(k for k, n in WIDTH.items() if n == array.shape[1])
        a = {"bufferView": len(views) - 1, "componentType": code, "count": len(array), "type": kind}
        if array.dtype == np.uint16 and kind != "SCALAR":
            a["normalized"] = True
        if box:
            a["min"], a["max"] = array.min(0).tolist(), array.max(0).tolist()
        blob.extend(array.tobytes())
        accessors.append(a)
        return len(accessors) - 1

    def primitives(parts, shut=None):
        out = []
        for i, part in enumerate(parts):
            at = {"POSITION": put((part["POSITION"] / 100).astype(np.float32), 34962, True)}
            for key in part:
                if key not in ("POSITION", "INDEX"):
                    v = part[key]
                    at[key] = put(v.astype(np.float32) if v.dtype == float else v, 34962)
            p = {"attributes": at, "indices": put(part["INDEX"], 34963), "material": i}
            if shut:
                to = shut[i]
                p["targets"] = [{
                    "POSITION": put(((to["POSITION"] - part["POSITION"]) / 100).astype(np.float32), 34962, True),
                    "NORMAL": put((to["NORMAL"] - part["NORMAL"]).astype(np.float32), 34962),
                    "TANGENT": put((to["TANGENT"] - part["TANGENT"])[:, :3].astype(np.float32), 34962),
                }]
            out.append(p)
        return out

    left = {"name": "Support hand", "primitives": primitives(support(glove), magazine(glove)), "weights": [0.0], "extras": {"targetNames": ["Magazine"]}}
    right = {"name": "Firing hand", "primitives": primitives(firing(glove))}
    blob.extend(b"\0" * (-len(blob) % 4))
    gltf = {
        "asset": {"version": "2.0", "generator": "scripts/make-pistol-hands.py"},
        "scene": 0,
        "scenes": [{"nodes": [0, 1]}],
        "nodes": [{"name": m["name"], "mesh": i} for i, m in enumerate((left, right))],
        "meshes": [left, right],
        "materials": [{"name": n} for n in ("twill", "padding", "fingers")],
        "accessors": accessors,
        "bufferViews": views,
        "buffers": [{"byteLength": len(blob)}],
    }
    text = json.dumps(gltf, separators=(",", ":")).encode()
    text += b" " * (-len(text) % 4)
    size = 28 + len(text) + len(blob)
    OUT.write_bytes(struct.pack("<4sIIII", b"glTF", 2, size, len(text), 0x4E4F534A) + text + struct.pack("<II", len(blob), 0x004E4942) + blob)
    print(OUT, size)


if __name__ == "__main__":
    main()
