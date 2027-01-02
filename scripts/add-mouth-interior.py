#!/usr/bin/env python3
"""Give the scanned faces a mouth: teeth, gums and tongue, and a dark mouth
bag behind the lips, all following `jawOpen`.

The scan's lips part (scripts/add-arkit-shapes.py), but behind them it has
only skin. The inside comes from the ICT Face Model Light (MIT,
assets-src/ict-facekit/): its mouth socket, its gums and tongue, and its
teeth, in its own head frame (centimetres, facing +Z).

1. Placement. A similarity fit lays ICT's head on each face through six
   points: the eyeball centres, the nose tip, the mouth corners and the
   middle of the lips' inner edge. The whole mouth is then pushed straight
   back until the inner lips stay at least LIP_CLEARANCE in front of the
   teeth, gums and tongue, shut and with the jaw open.
2. The jaw. How far the scan's chin turns on `jawOpen` is fitted as a
   rotation about a left-right hinge. Each ICT vertex follows that
   rotation by the share of ICT's own jaw rotation its `jawOpen` offset
   shows: the lower teeth all of it, the tongue and the floor of the bag
   most of it, the upper teeth and palate none.
3. Each face gets a node `<face> mouth` in its scenes, one mesh of three
   parts (bag, gums and tongue, teeth) with one morph target, `jawOpen`.
   src/skin.rs drives it with the face's own `jawOpen` weight.

Run after scripts/add-arkit-shapes.py (the jaw comes from its `jawOpen`):

    uv run -q --with numpy --with scipy python scripts/add-mouth-interior.py

Rewrites assets/kit/torso.glb; running it again gives the same file.
"""

import importlib.util
from pathlib import Path

import numpy as np
from scipy.optimize import least_squares
from scipy.spatial import cKDTree

ROOT = Path(__file__).resolve().parent.parent
spec = importlib.util.spec_from_file_location("arkit", ROOT / "scripts/add-arkit-shapes.py")
arkit = importlib.util.module_from_spec(spec)
spec.loader.exec_module(arkit)
cars = arkit.cars

MODEL = ROOT / "assets" / "kit" / "torso.glb"
ICT = ROOT / "assets-src" / "ict-facekit"
ARRAY_BUFFER, ELEMENT_ARRAY_BUFFER = 34962, 34963
# Each face, its eyeball nodes and the scenes it is drawn in.
FACES = {
    "face1": ("face1 eye", ["Head", "Observer head"]),
    "Veteran head": ("Veteran eye", ["Veteran head"]),
}
# ICT's vertex ranges (assets-src/ict-facekit/README.md).
SOCKET, GUMS, TEETH = (11248, 13294), (14062, 17039), (17039, 21451)
FACE_END = 9409
EYES = ((21451, 23021), (23021, 24591))
PARTS = (
    # name, ICT range, colour, roughness
    # Darker than life: nothing shades the inside of the mouth in game.
    ("bag", SOCKET, (0.04, 0.012, 0.012), 0.9),
    ("gums and tongue", GUMS, (0.26, 0.07, 0.07), 0.6),
    ("teeth", TEETH, (0.55, 0.51, 0.43), 0.4),
)
LIP_CLEARANCE = 0.0015
# How far behind the lips' inner edge their inner sheets count as lip.
LIP_REACH = 0.009
# The mouth's back stays this far in front of the scan's cavity wall; only
# what lies deeper than SQUASH_FROM (behind the last molars) is folded.
WALL_CLEARANCE, SQUASH_FROM = 0.004, -0.075
# The scan's mouth: corners and the middle of the lips' inner edge (where
# the two lips' sheets meet behind their contact), head frame, metres.
SCAN_CORNER = (0.0206, 0.5890, -0.1300)
SCAN_INNER = (0.0, 0.5905, -0.1340)
NOSE_TIP = (0.0, 0.6235)


def load_obj(path):
    v, f = [], []
    for line in path.read_text().splitlines():
        if line.startswith("v "):
            v.append([float(x) for x in line.split()[1:4]])
        elif line.startswith("f "):
            idx = [int(t.split("/")[0]) - 1 for t in line.split()[1:]]
            f += [[idx[0], idx[k], idx[k + 1]] for k in range(1, len(idx) - 1)]
    return np.array(v), np.array(f, np.int64)


def ict_landmarks(v, f):
    """Eye centres, nose tip, mouth corners (subject's left first) and the
    middle of the lips' inner edge, in ICT's frame."""
    soc = np.arange(*SOCKET)
    rim = np.intersect1d(np.unique(f[(f < FACE_END).any(1) & np.isin(f, soc).any(1)]), soc)
    r = v[rim]
    mid = r[np.abs(r[:, 0]) < 0.3]
    face = v[:FACE_END]
    return np.array([
        v[slice(*EYES[0])].mean(0), v[slice(*EYES[1])].mean(0),
        face[np.argmax(face[:, 2])],
        r[np.argmax(r[:, 0])], r[np.argmin(r[:, 0])],
        [0.0, mid[:, 1].mean(), mid[:, 2].mean()],
    ])


def to_head(p):
    """ICT's frame (cm, facing +Z) turned to face -Z, in metres."""
    return p * np.array([-0.01, 0.01, -0.01])


def hinge(points, deltas):
    """A rotation about a left-right axis that best moves `points` by
    `deltas`: angle (radians, chin down positive) and the axis's (y, z)."""
    def residual(x):
        a, y0, z0 = x
        c, s = np.cos(a), np.sin(a)
        dy, dz = points[:, 1] - y0, points[:, 2] - z0
        moved = np.c_[points[:, 0], y0 + c * dy - s * dz, z0 + s * dy + c * dz]
        return (moved - points - deltas).ravel()
    fit = least_squares(residual, [0.2, points[:, 1].mean() + 0.05, points[:, 2].mean() + 0.08])
    return fit.x, np.sqrt(np.mean(fit.fun ** 2))


def turn(points, x, share=1.0):
    a, y0, z0 = x
    a = a * np.asarray(share)
    c, s = np.cos(a), np.sin(a)
    dy, dz = points[:, 1] - y0, points[:, 2] - z0
    return np.c_[points[:, 0], y0 + c * dy - s * dz, z0 + s * dy + c * dz]


def read(glb, acc):
    a = glb.doc["accessors"][acc]
    if "sparse" not in a:
        return glb.view(acc).astype(np.float64)
    out = np.zeros((a["count"], 3))
    sp = a["sparse"]
    views = glb.doc["bufferViews"]
    i = np.frombuffer(glb.bin, np.uint32, sp["count"], views[sp["indices"]["bufferView"]].get("byteOffset", 0))
    out[i] = np.frombuffer(glb.bin, np.float32, sp["count"] * 3,
                           views[sp["values"]["bufferView"]].get("byteOffset", 0)).reshape(-1, 3)
    return out


def inner_lips(scan):
    """The lips as seen from inside the mouth: their fronts and the first
    LIP_REACH of the two sheets that run back from where they meet."""
    return ((np.abs(scan[:, 0]) < 0.022) & (scan[:, 1] > 0.565) & (scan[:, 1] < 0.61)
            & (scan[:, 2] < SCAN_INNER[2] + LIP_REACH))


def lip_depth(lip, pts):
    """How far behind the deepest inner-lip vertex within 2 mm (seen from
    the front) each point lies; +inf where no lip is in front of it."""
    tree = cKDTree(lip[:, :2])
    out = np.full(len(pts), np.inf)
    for k, js in enumerate(tree.query_ball_point(pts[:, :2], 0.002)):
        if js:
            out[k] = pts[k, 2] - lip[js, 2].max()
    return out


def cavity_wall(scan):
    """The front of the back wall of the scan's own mouth cavity."""
    back = (np.abs(scan[:, 0]) < 0.02) & (scan[:, 1] > 0.565) & (scan[:, 1] < 0.615) & (scan[:, 2] > -0.075) \
        & (scan[:, 2] < 0.0)
    return np.percentile(scan[back, 2], 5)


def squash(p, wall, deepest):
    """Fold the back of the mouth (ICT's reaches into the throat) in front
    of the scan's cavity wall, leaving the teeth as they are. `deepest` is
    the deepest z of the whole mouth, so all parts fold alike."""
    room = wall - WALL_CLEARANCE
    if deepest <= room:
        return p
    z = p[:, 2]
    k = (room - SQUASH_FROM) / (deepest - SQUASH_FROM)
    return np.c_[p[:, :2], np.where(z > SQUASH_FROM, SQUASH_FROM + (z - SQUASH_FROM) * k, z)]


def main():
    glb = cars.Glb(MODEL)
    doc = glb.doc
    v0, f = load_obj(ICT / "generic_neutral_mesh.obj")
    v1, _ = load_obj(ICT / "jawOpen.obj")
    src = to_head(ict_landmarks(v0, f))
    ict = to_head(v0)
    ict_jaw = to_head(v1) - ict
    for name, (eyes, scenes) in FACES.items():
        node = next(n for n in doc["nodes"] if n.get("name") == name)
        mesh = doc["meshes"][node["mesh"]]
        (prim,) = mesh["primitives"]
        scan = glb.view(prim["attributes"]["POSITION"]).astype(np.float64)
        tris = glb.view(prim["indices"]).reshape(-1, 3).astype(np.int64)
        names = mesh["extras"]["targetNames"]
        jaw = read(glb, prim["targets"][names.index("jawOpen")]["POSITION"])
        centres = {n["name"]: np.array(n["translation"]) for n in doc["nodes"] if n.get("name", "").startswith(eyes)}
        tip = arkit.front_point(scan, tris, NOSE_TIP)
        corner = np.array(SCAN_CORNER)
        by_side = sorted(centres.values(), key=lambda c: c[0])
        dst = np.array([by_side[0] if src[0, 0] < 0 else by_side[1],
                        by_side[0] if src[1, 0] < 0 else by_side[1], tip,
                        corner * [np.sign(src[3, 0]), 1, 1], corner * [np.sign(src[4, 0]), 1, 1], SCAN_INNER])
        rigid, scale = arkit.similarity(src, dst)
        placed = rigid(ict)
        miss = np.linalg.norm(rigid(src) - dst, axis=1)
        print(f"{name}: ICT scaled by {scale:.3f}, landmarks within {miss.max() * 1000:.1f} mm")

        # The scan's jaw, from its chin and lower lip.
        chin = (np.abs(scan[:, 0]) < 0.02) & (scan[:, 1] > 0.54) & (scan[:, 1] < 0.585) & (scan[:, 2] < -0.125)
        scan_hinge, err = hinge(scan[chin], jaw[chin])
        print(f"  jaw: {np.degrees(scan_hinge[0]):.1f} deg about y {scan_hinge[1]:.3f} z {scan_hinge[2]:.3f} "
              f"(fit within {err * 1000:.1f} mm rms)")
        # ICT's own jaw, from its lower teeth.
        lower = np.arange(*TEETH)[np.linalg.norm(ict_jaw[slice(*TEETH)], axis=1) > 1e-4]
        turned = rigid(ict + ict_jaw)
        ict_hinge, _ = hinge(placed[lower], turned[lower] - placed[lower])
        full = turn(placed, ict_hinge) - placed
        moved = turned - placed
        share = np.clip((moved * full).sum(1) / np.maximum((full * full).sum(1), 1e-12), 0.0, 1.0)

        parts = []
        for part, (a, b), colour, rough in PARTS:
            keep = f[((f >= a) & (f < b)).all(1)]
            used = np.unique(keep)
            remap = np.full(len(ict), -1)
            remap[used] = np.arange(len(used))
            parts.append([part, placed[used], share[used], remap[keep], colour, rough])
        # Push the mouth back until the lips stay in front of it, shut and
        # open.
        lips = inner_lips(scan)
        back = 0.0
        for w in (0.0, 1.0):
            for part, p, s, _, _, _ in parts[1:]:
                depth = lip_depth((scan + jaw * w)[lips], turn(p, scan_hinge, s * w))
                back = max(back, LIP_CLEARANCE - depth.min())
        wall = cavity_wall(scan)
        print(f"  pushed back {back * 1000:.1f} mm; cavity wall at z {wall:.3f}")
        deepest = max(q[:, 2].max() for _, q, _, _, _, _ in parts) + back
        primitives = []
        for part, p, s, t, colour, rough in parts:
            p = p + [0.0, 0.0, back]
            rest = squash(p, wall, deepest)
            d = squash(turn(p, scan_hinge, s), wall, deepest) - rest
            p = rest
            normals = arkit.vertex_normals(p, t)
            material = f"{name} · mouth {part}"
            mat = next((i for i, m in enumerate(doc["materials"]) if m.get("name") == material), None)
            if mat is None:
                doc["materials"].append({"name": material})
                mat = len(doc["materials"]) - 1
            doc["materials"][mat].update({
                "name": material,
                "pbrMetallicRoughness": {"baseColorFactor": [*colour, 1.0], "metallicFactor": 0.0,
                                         "roughnessFactor": rough},
            })
            pos = glb.append(p.astype(np.float32), ARRAY_BUFFER, "VEC3")
            primitives.append({
                "attributes": {"POSITION": pos, "NORMAL": glb.append(normals.astype(np.float32), ARRAY_BUFFER, "VEC3")},
                "indices": glb.append(t.astype(np.uint32).ravel(), ELEMENT_ARRAY_BUFFER, "SCALAR"),
                "material": mat,
                "targets": [{"POSITION": arkit.append_sparse(glb, d.astype(np.float32))}],
            })
        mouth = {"name": f"{name} mouth", "primitives": primitives, "weights": [0.0],
                 "extras": {"targetNames": ["jawOpen"]}}
        node_name = f"{name} mouth"
        existing = next((i for i, n in enumerate(doc["nodes"]) if n.get("name") == node_name), None)
        if existing is None:
            doc["meshes"].append(mouth)
            doc["nodes"].append({"name": node_name, "mesh": len(doc["meshes"]) - 1})
            existing = len(doc["nodes"]) - 1
        else:
            doc["meshes"][doc["nodes"][existing]["mesh"]] = mouth
        for scene in doc["scenes"]:
            if scene.get("name") in scenes and existing not in scene["nodes"]:
                scene["nodes"].append(existing)
    arkit.compact(glb)
    glb.save(MODEL)


if __name__ == "__main__":
    main()
