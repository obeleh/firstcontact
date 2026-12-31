#!/usr/bin/env python3
"""Build the skinned soldier body from the MakeHuman CC0 base mesh.

The body is one continuous mesh on one skeleton, fitted to the proportions of
`Figure` in src/injury.rs so that the drawn joints meet the server's damage
volumes. The head, the boots, the carrier and other hard equipment stay the
existing kit models and ride on the bones. This writes:

- assets/kit/soldier.glb: the skinned body (jacket, trousers, gloves, neck).
- src/skeleton_rest.rs: the bone names, parents and rest joints for the solver.

    uv run --no-project --with numpy python scripts/make-skinned-soldier.py

MakeHuman's assets are CC0. The data is fetched at a pinned commit into
tmp/makehuman unless MAKEHUMAN_DATA points at an existing copy of
makehuman/data.
"""

import json
import os
import struct
import subprocess
from pathlib import Path

import numpy as np

ROOT = Path(__file__).resolve().parent.parent
COMMIT = "a8bc2d54ff0ac92e78ff71431b1023eda42bf482"
OUT = ROOT / "assets" / "kit" / "soldier.glb"
RUST = ROOT / "src" / "skeleton_rest.rs"


def makehuman():
    if "MAKEHUMAN_DATA" in os.environ:
        return Path(os.environ["MAKEHUMAN_DATA"])
    repo = ROOT / "tmp" / "makehuman"
    data = repo / "makehuman" / "data"
    if not (data / "3dobjs" / "base.obj").exists():
        repo.parent.mkdir(exist_ok=True)
        run = lambda *a: subprocess.run(a, check=True, cwd=repo if repo.exists() else repo.parent)
        run("git", "clone", "-q", "--filter=blob:none", "--no-checkout",
            "https://github.com/makehumancommunity/makehuman.git", str(repo))
        run("git", "sparse-checkout", "set", "makehuman/data/3dobjs", "makehuman/data/rigs",
            "makehuman/data/targets/macrodetails")
        run("git", "checkout", "-q", COMMIT)
    return data


MH = makehuman()

# An adult, fit man of average weight with MakeHuman's default ethnic mix.
RECIPE = {
    "macrodetails/universal-male-young-averagemuscle-averageweight": 0.5,
    "macrodetails/universal-male-young-maxmuscle-averageweight": 0.5,
    "macrodetails/african-male-young": 1 / 3,
    "macrodetails/asian-male-young": 1 / 3,
    "macrodetails/caucasian-male-young": 1 / 3,
}

# Figure's proportions (src/injury.rs).
PELVIS = 0.855
HIP_X = 0.103
THIGH = 0.4
SHIN = 0.4
SHOULDER = np.array([0.208, 0.446, -0.015])  # from the pelvis, per side
UPPER_ARM = 0.32
FOREARM = 0.26

# Bones kept for the game; every other MakeHuman bone gives its weights to the
# nearest kept ancestor.
SIDES = ("L", "R")
KEEP = ["root", "spine05", "spine03", "spine01", "neck01", "head"]
for s in SIDES:
    KEEP += [f"{b}.{s}" for b in ("clavicle", "upperarm01", "upperarm02", "lowerarm01", "lowerarm02", "wrist")]
    KEEP += [f"finger{f}-{j}.{s}" for f in range(1, 6) for j in range(1, 4)]
    KEEP += [f"{b}.{s}" for b in ("upperleg01", "upperleg02", "lowerleg01", "lowerleg02", "foot")]


def read_obj():
    verts, uvs, faces, groups = [], [], [], []
    group = None
    for line in (MH / "3dobjs" / "base.obj").read_text().splitlines():
        if line.startswith("v "):
            verts.append([float(x) for x in line.split()[1:4]])
        elif line.startswith("vt "):
            uvs.append([float(x) for x in line.split()[1:3]])
        elif line.startswith("g "):
            group = line[2:].strip()
        elif line.startswith("f ") and group == "body":
            corners = [c.split("/") for c in line.split()[1:]]
            faces.append(([int(c[0]) - 1 for c in corners], [int(c[1]) - 1 for c in corners]))
    return np.array(verts), np.array(uvs), faces


def read_target(name):
    idx, delta = [], []
    for line in (MH / "targets" / f"{name}.target").read_text().splitlines():
        if line and not line.startswith("#"):
            parts = line.split()
            idx.append(int(parts[0]))
            delta.append([float(x) for x in parts[1:4]])
    return np.array(idx, np.int64), np.array(delta, np.float64).reshape(-1, 3)


def to_soldier(p):
    """MakeHuman decimetres facing +Z to metres facing -Z, the left side on -X."""
    p = np.asarray(p) * 0.1
    return np.stack([-p[..., 0], p[..., 1], -p[..., 2]], axis=-1)


def unit(v):
    return v / np.linalg.norm(v, axis=-1, keepdims=True)


def load():
    verts, uvs, faces = read_obj()
    for name, weight in RECIPE.items():
        idx, delta = read_target(name)
        verts[idx] += weight * delta
    skel = json.loads((MH / "rigs" / "default.mhskel").read_text())
    joint = {n: to_soldier(verts[ids].mean(axis=0)) for n, ids in skel["joints"].items()}
    bones = skel["bones"]
    heads = {b: joint[v["head"]] for b, v in bones.items()}
    tails = {b: joint[v["tail"]] for b, v in bones.items()}
    parents = {b: v["parent"] for b, v in bones.items()}
    weights = json.loads((MH / "rigs" / "default_weights.mhw").read_text())["weights"]
    return to_soldier(verts), uvs, faces, heads, tails, parents, weights


def kept_owner(bone, parents):
    while bone not in KEEP:
        bone = parents[bone]
    return bone


def main():
    verts, uvs, faces, heads, tails, parents, mh_weights = load()
    nverts = len(verts)

    # Weights onto kept bones.
    W = np.zeros((nverts, len(KEEP)))
    for bone, pairs in mh_weights.items():
        k = KEEP.index(kept_owner(bone, parents))
        for v, w in pairs:
            W[v, k] += w
    W /= np.maximum(W.sum(1, keepdims=True), 1e-9)

    # Fit to Figure. Every kept bone gets an affine map: segments scale along
    # their axis so the limbs reach Figure's lengths, and everything else moves
    # rigidly with the joint it hangs from.
    hips = (heads["upperleg01.L"] + heads["upperleg01.R"]) / 2
    lift = np.array([0.0, PELVIS - hips[1], -hips[2]])
    new = {}

    out_joints = {}
    for s, sign in zip(SIDES, (-1.0, 1.0)):
        hip_new = np.array([sign * HIP_X, PELVIS, 0.0])
        knee_old, ankle_old = heads[f"lowerleg01.{s}"], heads[f"foot.{s}"]
        hip_old = heads[f"upperleg01.{s}"]
        thigh_dir = unit(knee_old - hip_old)
        knee_new = hip_new + thigh_dir * THIGH
        ankle_new = knee_new + unit(ankle_old - knee_old) * SHIN
        shoulder_new = np.array([sign * SHOULDER[0], PELVIS + SHOULDER[1], SHOULDER[2]])
        shoulder_old = heads[f"upperarm01.{s}"]
        elbow_old, wrist_old = heads[f"lowerarm01.{s}"], heads[f"wrist.{s}"]
        elbow_new = shoulder_new + unit(elbow_old - shoulder_old) * UPPER_ARM
        wrist_new = elbow_new + unit(wrist_old - elbow_old) * FOREARM
        segs = [
            ([f"upperleg01.{s}", f"upperleg02.{s}"], hip_old, knee_old, hip_new, knee_new),
            ([f"lowerleg01.{s}", f"lowerleg02.{s}"], knee_old, ankle_old, knee_new, ankle_new),
            ([f"upperarm01.{s}", f"upperarm02.{s}"], shoulder_old, elbow_old, shoulder_new, elbow_new),
            ([f"lowerarm01.{s}", f"lowerarm02.{s}"], elbow_old, wrist_old, elbow_new, wrist_new),
        ]
        for bones, a0, b0, a1, b1 in segs:
            for b in bones:
                new[b] = ("seg", a0, b0, a1, b1)
        for b in [f"foot.{s}"]:
            new[b] = ("move", ankle_old, ankle_new)
        for b in [f"wrist.{s}"] + [f"finger{f}-{j}.{s}" for f in range(1, 6) for j in range(1, 4)]:
            new[b] = ("move", wrist_old, wrist_new)
        clav_old = heads[f"clavicle.{s}"]
        new[f"clavicle.{s}"] = ("seg", clav_old, shoulder_old, clav_old + lift, shoulder_new)
        out_joints[s] = dict(hip=hip_new, knee=knee_new, ankle=ankle_new, shoulder=shoulder_new, elbow=elbow_new, wrist=wrist_new)
    for b in ["root", "spine05", "spine03", "spine01", "neck01", "head"]:
        new[b] = ("move", np.zeros(3), lift)

    def apply(bone, p):
        m = new[bone]
        if m[0] == "move":
            return p + (m[2] - m[1])
        _, a0, b0, a1, b1 = m
        d0, d1 = b0 - a0, b1 - a1
        l0, l1 = np.linalg.norm(d0), np.linalg.norm(d1)
        u0, u1 = d0 / l0, d1 / l1
        rot = rotation_between(u0, u1)
        rel = p - a0
        along = rel @ u0
        across = rel - np.outer(along, u0) if rel.ndim == 2 else rel - along * u0
        if rel.ndim == 2:
            return a1 + (np.outer(along * l1 / l0, u1)) + across @ rot.T
        return a1 + along * l1 / l0 * u1 + rot @ across

    fitted = np.zeros_like(verts)
    for k, b in enumerate(KEEP):
        w = W[:, k]
        nz = w > 0
        if nz.any():
            fitted[nz] += w[nz, None] * apply(b, verts[nz])
    rest = {b: apply(b, heads[b]) for b in KEEP}
    tail = {b: apply(b, tails[b]) for b in KEEP}
    # Pin the limb joints exactly.
    for s in SIDES:
        j = out_joints[s]
        rest[f"upperleg01.{s}"], rest[f"lowerleg01.{s}"], rest[f"foot.{s}"] = j["hip"], j["knee"], j["ankle"]
        rest[f"upperarm01.{s}"], rest[f"lowerarm01.{s}"], rest[f"wrist.{s}"] = j["shoulder"], j["elbow"], j["wrist"]

    # Regions by dominant bone.
    dominant = np.array(KEEP)[W.argmax(1)]
    def region(b):
        if b == "head":
            return "cut"
        if b.startswith("foot"):
            return "cut"
        if b.startswith(("wrist", "finger")):
            return "glove"
        if b == "neck01":
            return "neck"
        if b.startswith(("root", "spine05", "upperleg", "lowerleg")):
            return "trousers"
        return "jacket"
    vregion = np.array([region(b) for b in dominant])

    # Push cloth out from the skin and smooth away the anatomy under it.
    normals = vertex_normals(fitted, faces)
    thickness = {"jacket": 0.013, "trousers": 0.014, "glove": 0.003, "neck": 0.0, "cut": 0.0}
    offset = np.array([thickness[r] for r in vregion])
    # Looser trouser legs above the knee and bloused over the boot tops.
    for s in SIDES:
        k = KEEP.index(f"upperleg02.{s}")
        offset += 0.012 * W[:, k] * (vregion == "trousers")
        k = KEEP.index(f"lowerleg02.{s}")
        offset += 0.010 * W[:, k] * (vregion == "trousers")
    # Ease in the sleeves, most at the upper arm.
    for s in SIDES:
        for bone, ease in (("upperarm01", 0.008), ("upperarm02", 0.01), ("lowerarm01", 0.007), ("lowerarm02", 0.004)):
            offset += ease * W[:, KEEP.index(f"{bone}.{s}")] * (vregion == "jacket")
    cloth = fitted + normals * offset[:, None]
    cloth = smooth(cloth, faces, (vregion == "jacket") | (vregion == "trousers"), 4, 0.5)
    cloth += normals * folds(cloth, vregion, rest)[:, None]
    cloth = smooth(cloth, faces, (vregion == "jacket") | (vregion == "trousers"), 1, 0.3)

    write_glb(cloth, uvs, faces, vregion, W, rest)
    write_rust(rest, tail, parents)
    lo, hi = cloth[vregion != "cut"].min(0), cloth[vregion != "cut"].max(0)
    print(f"wrote {OUT.relative_to(ROOT)}: bbox {lo.round(3)} {hi.round(3)}")
    for s in SIDES:
        j = out_joints[s]
        print(s, {k: v.round(3).tolist() for k, v in j.items()})


def folds(p, vregion, rest):
    """Cloth relief: rings of compression folds where sleeves and trouser legs
    gather at the elbows and knees, and the trousers bunching over the boots."""
    out = np.zeros(len(p))
    rng = np.random.default_rng(7)
    for s in SIDES:
        places = [
            ("jacket", rest[f"upperarm01.{s}"], rest[f"lowerarm01.{s}"], rest[f"wrist.{s}"], 0.045, 0.0035, 0.032),
            ("trousers", rest[f"upperleg01.{s}"], rest[f"lowerleg01.{s}"], rest[f"foot.{s}"], 0.07, 0.004, 0.04),
            ("trousers", rest[f"lowerleg01.{s}"], rest[f"foot.{s}"] + np.array([0, 0.11, 0]), rest[f"foot.{s}"], 0.05, 0.005, 0.03),
        ]
        for region, a, joint, b, reach, depth, period in places:
            mask = vregion == region
            axis = joint - a
            axis /= np.linalg.norm(axis)
            along = (p - joint) @ axis
            radial = p - joint - np.outer(along, axis)
            close = np.linalg.norm(radial, axis=1) < 0.13
            # Rings broken up around the limb, so the folds read as cloth.
            angle = np.arctan2(radial @ np.cross(axis, [0, 0, 1.0]), radial @ np.array([0, 0, 1.0]))
            phase = rng.uniform(0, 2 * np.pi)
            wave = np.sin(2 * np.pi * along / period + 1.7 * np.sin(2 * angle + phase))
            fall = np.clip(1 - np.abs(along) / reach, 0, 1) ** 1.5
            out += mask * close * depth * fall * wave
    return out


def reject(v, axis):
    return v - axis * np.dot(v, axis)


def rotation_between(a, b):
    v = np.cross(a, b)
    c = float(np.dot(a, b))
    if np.linalg.norm(v) < 1e-9:
        return np.eye(3)
    vx = np.array([[0, -v[2], v[1]], [v[2], 0, -v[0]], [-v[1], v[0], 0]])
    return np.eye(3) + vx + vx @ vx * (1 / (1 + c))


def triangles(faces):
    for vs, ts in faces:
        for i in range(1, len(vs) - 1):
            yield (vs[0], vs[i], vs[i + 1]), (ts[0], ts[i], ts[i + 1])


def vertex_normals(p, faces):
    n = np.zeros_like(p)
    for (a, b, c), _ in triangles(faces):
        fn = np.cross(p[b] - p[a], p[c] - p[a])
        n[a] += fn
        n[b] += fn
        n[c] += fn
    return unit(n + 1e-12)


def smooth(p, faces, mask, iterations, amount):
    nbrs = [set() for _ in range(len(p))]
    for vs, _ in faces:
        for i in range(len(vs)):
            a, b = vs[i], vs[(i + 1) % len(vs)]
            nbrs[a].add(b)
            nbrs[b].add(a)
    p = p.copy()
    idx = np.nonzero(mask)[0]
    for _ in range(iterations):
        avg = np.array([p[list(nbrs[i])].mean(0) if nbrs[i] else p[i] for i in idx])
        p[idx] += amount * (avg - p[idx])
    return p


def write_glb(pos, uvs, faces, vregion, W, rest):
    regions = ["jacket", "trousers", "glove", "neck"]
    # Split vertices per (vertex, uv) corner and per region.
    nodes_bin = bytearray()
    accessors, views, meshes = [], [], []

    def add(arr, target=None, kind=None):
        arr = np.ascontiguousarray(arr)
        while len(nodes_bin) % 4:
            nodes_bin.append(0)
        off = len(nodes_bin)
        nodes_bin.extend(arr.tobytes())
        view = {"buffer": 0, "byteOffset": off, "byteLength": arr.nbytes}
        if target:
            view["target"] = target
        views.append(view)
        comp = {np.float32: 5126, np.uint32: 5125, np.uint16: 5123, np.uint8: 5121}[arr.dtype.type]
        n = arr.shape[1] if arr.ndim > 1 else 1
        acc = {"bufferView": len(views) - 1, "componentType": comp, "count": len(arr),
               "type": kind or {1: "SCALAR", 2: "VEC2", 3: "VEC3", 4: "VEC4"}[n]}
        if acc["type"] == "VEC3" and comp == 5126:
            acc["min"] = arr.min(0).tolist()
            acc["max"] = arr.max(0).tolist()
        accessors.append(acc)
        return len(accessors) - 1

    # Camo density matching the other kit garments (~3.3 UV per metre). The
    # MakeHuman atlas spans about 1.9 m per UV unit.
    uv_scale = 6.2
    top = np.argsort(-W, axis=1)[:, :4]
    topw = np.take_along_axis(W, top, 1)
    topw /= np.maximum(topw.sum(1, keepdims=True), 1e-9)
    for r in regions:
        corner = {}
        P, T, J, WW, I = [], [], [], [], []
        for (vs, ts) in triangles(faces):
            names = [vregion[v] for v in vs]
            if "cut" in names or max(set(names), key=names.count) != r:
                continue
            tri = []
            for v, t in zip(vs, ts):
                key = (v, t)
                if key not in corner:
                    corner[key] = len(P)
                    P.append(pos[v])
                    T.append(uvs[t])
                    J.append(top[v])
                    WW.append(topw[v])
                tri.append(corner[key])
            I.append(tri)
        if not I:
            continue
        P = np.array(P, np.float32)
        T = np.array(T, np.float32)
        T = np.stack([T[:, 0], 1 - T[:, 1]], 1)
        if r in ("jacket", "trousers"):
            T = T * uv_scale
        elif r == "glove":
            # About one patchwork tile of the first-person glove per hand.
            T = T * 9.0
        N = np.zeros_like(P)
        Ia = np.array(I)
        fn = np.cross(P[Ia[:, 1]] - P[Ia[:, 0]], P[Ia[:, 2]] - P[Ia[:, 0]])
        for k in range(3):
            np.add.at(N, Ia[:, k], fn)
        N = (N / np.maximum(np.linalg.norm(N, axis=1, keepdims=True), 1e-12)).astype(np.float32)
        prim = {
            "attributes": {
                "POSITION": add(P, 34962),
                "NORMAL": add(N, 34962),
                "TEXCOORD_0": add(T, 34962),
                "JOINTS_0": add(np.array(J, np.uint16), 34962),
                "WEIGHTS_0": add(np.array(WW, np.float32), 34962),
            },
            "indices": add(Ia.astype(np.uint32).reshape(-1), 34963),
            "material": regions.index(r),
        }
        meshes.append({"name": r, "primitives": [prim]})

    # Joint nodes: identity rotations, translations from the parent's rest head.
    parent_of = {}
    for b in KEEP:
        p = b
        while True:
            p = MH_PARENTS[p]
            if p is None or p in KEEP:
                break
        parent_of[b] = p
    nodes = []
    index = {b: i for i, b in enumerate(KEEP)}
    for b in KEEP:
        p = parent_of[b]
        t = rest[b] - (rest[p] if p else 0)
        node = {"name": b, "translation": [float(x) for x in t]}
        kids = [index[c] for c in KEEP if parent_of[c] == b]
        if kids:
            node["children"] = kids
        nodes.append(node)
    ibm = np.zeros((len(KEEP), 4, 4), np.float32)
    for i, b in enumerate(KEEP):
        m = np.eye(4, dtype=np.float32)
        m[:3, 3] = -rest[b]
        ibm[i] = m.T  # column-major
    ibm_acc = add(ibm.reshape(len(KEEP), 16), kind="MAT4")
    accessors[ibm_acc]["type"] = "MAT4"
    skin = {"joints": list(range(len(KEEP))), "inverseBindMatrices": ibm_acc, "skeleton": 0}
    mesh_nodes = []
    for m_i, m in enumerate(meshes):
        nodes.append({"name": m["name"], "mesh": m_i, "skin": 0})
        mesh_nodes.append(len(nodes) - 1)
    materials = [
        {"name": "Uniform jacket", "pbrMetallicRoughness": {"baseColorFactor": [0.38, 0.40, 0.32, 1], "metallicFactor": 0, "roughnessFactor": 0.95}},
        {"name": "Uniform trousers", "pbrMetallicRoughness": {"baseColorFactor": [0.38, 0.40, 0.32, 1], "metallicFactor": 0, "roughnessFactor": 0.95}},
        {"name": "Field glove", "pbrMetallicRoughness": {"baseColorTexture": {"index": 0}, "baseColorFactor": [0.5, 0.5, 0.5, 1], "metallicFactor": 0, "roughnessFactor": 0.8}},
        {"name": "Skin", "pbrMetallicRoughness": {"baseColorFactor": [0.30, 0.17, 0.11, 1], "metallicFactor": 0, "roughnessFactor": 0.6}},
    ]
    gltf = {
        "asset": {"version": "2.0", "generator": "scripts/make-skinned-soldier.py"},
        "scene": 0,
        "scenes": [{"name": "Soldier", "nodes": [0] + mesh_nodes}],
        "nodes": nodes,
        "meshes": meshes,
        "skins": [skin],
        "materials": materials,
        # The first-person glove's patchwork, shared from the kit folder.
        "images": [{"uri": "field-glove-0.png"}],
        "samplers": [{"wrapS": 10497, "wrapT": 10497}],
        "textures": [{"source": 0, "sampler": 0}],
        "accessors": accessors,
        "bufferViews": views,
        "buffers": [{"byteLength": len(nodes_bin)}],
    }
    js = json.dumps(gltf, separators=(",", ":")).encode()
    js += b" " * (-len(js) % 4)
    while len(nodes_bin) % 4:
        nodes_bin.append(0)
    body = struct.pack("<I4s", len(js), b"JSON") + js + struct.pack("<I4s", len(nodes_bin), b"BIN\0") + bytes(nodes_bin)
    OUT.write_bytes(struct.pack("<4sII", b"glTF", 2, 12 + len(body)) + body)


def write_rust(rest, tail, parents):
    lines = [
        "// @generated by scripts/make-skinned-soldier.py. Do not edit by hand.",
        "//! The skinned soldier's bones at rest, in the soldier frame: metres from",
        "//! the feet, facing -Z. Joint nodes are unrotated, so a bone's bind pose",
        "//! is a translation to its head.",
        "use bevy::math::Vec3;",
        "",
        "pub struct RestBone {",
        "    pub name: &'static str,",
        "    pub parent: Option<usize>,",
        "    pub head: Vec3,",
        "    pub tail: Vec3,",
        "}",
        "",
        f"pub const BONES: [RestBone; {len(KEEP)}] = [",
    ]
    for b in KEEP:
        p = b
        while True:
            p = parents[p]
            if p is None or p in KEEP:
                break
        par = f"Some({KEEP.index(p)})" if p else "None"
        h, t = rest[b], tail[b]
        lines.append(
            f"    RestBone {{ name: {json.dumps(b)}, parent: {par}, head: Vec3::new({h[0]:.4f}, {h[1]:.4f}, {h[2]:.4f}), tail: Vec3::new({t[0]:.4f}, {t[1]:.4f}, {t[2]:.4f}) }},"
        )
    lines.append("];")
    lines.append("")
    for i, b in enumerate(KEEP):
        const = b.upper().replace(".", "_").replace("-", "_")
        lines.append(f"pub const {const}: usize = {i};")
    RUST.write_text("\n".join(lines) + "\n")


if __name__ == "__main__":
    MH_PARENTS = {b: v["parent"] for b, v in json.loads((MH / "rigs" / "default.mhskel").read_text())["bones"].items()}
    main()
