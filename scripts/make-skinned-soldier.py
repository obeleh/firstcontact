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
    arm = np.array([b.startswith(("upperarm", "lowerarm", "wrist", "finger")) for b in dominant])
    vregion = classify(fitted, arm, np.array([region(b) for b in dominant]), rest)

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
    # Cloth spans the hollows of the body under it, the seat cleft, crotch,
    # navel and the dip between the pecs: each slice of the torso and of each
    # thigh moves out to its convex hull.
    y = fitted[:, 1]
    band = lambda lo, hi, edge: np.clip((y - lo) / edge, 0, 1) * np.clip((hi - y) / edge, 0, 1)
    drape = ~arm * ((vregion == "jacket") | (vregion == "trousers")) * band(0.6, 1.36, 0.08)
    cloth += drape[:, None] * (hull_out(cloth, drape > 0) - cloth)
    cloth = smooth(cloth, faces, drape > 0, 14, 0.5)
    skin = smooth(fitted, faces, drape > 0, 20, 0.5)
    rise = ((cloth - skin) * normals).sum(1)
    cloth += normals * np.maximum(0.6 * offset - rise, 0)[:, None]
    cloth += normals * folds(cloth, vregion, rest)[:, None]
    cloth += normals * inner_thigh(cloth, vregion)[:, None]
    cloth += back_profile(cloth, arm, vregion)
    cloth[:, 2] += crotch_back(cloth, vregion)
    # Round the filled crotch into the thighs over about 7 cm.
    cx, cy = cloth[:, 0], cloth[:, 1]
    crotch = (vregion == "trousers") & (np.abs(cx) < 0.07) & (cy > 0.69) & (cy < 0.82)
    cloth = smooth(cloth, faces, crotch, 6, 0.5)
    cloth = smooth(cloth, faces, (vregion == "jacket") | (vregion == "trousers"), 1, 0.3)

    # Straight seams: each face takes the region of its centre, and the
    # vertices on a seam sit on the seam's plane.
    tris = list(triangles(faces))
    tri_v = np.array([vs for vs, _ in tris])
    tri_arm = arm[tri_v].sum(1) >= 2
    round_cuffs(cloth, W, tri_v[tri_arm], rest)
    fregion = classify(cloth[tri_v].mean(1), tri_arm, None, rest)
    cloth = snap_seams(cloth, tri_v, fregion, tri_arm)
    # A neck triangle with all three corners on the jacket cuts a
    # pointed tab into the camouflage. Continue the shirt across those
    # tabs after fitting the seam, keeping the shared positions intact.
    on_jacket = np.isin(tri_v, tri_v[fregion == "jacket"])
    fregion[(fregion == "neck") & on_jacket.all(axis=1)] = "jacket"

    W = seat_band(W, fitted, vregion)
    shape_sleeves(W, cloth, vregion, rest)
    shapes = correctives(cloth, vertex_normals(cloth, faces), vregion, rest)
    write_glb(cloth, uvs, tris, fregion, W, rest, shapes)
    write_rust(rest, tail, parents)
    lo, hi = cloth[vregion != "cut"].min(0), cloth[vregion != "cut"].max(0)
    print(f"wrote {OUT.relative_to(ROOT)}: bbox {lo.round(3)} {hi.round(3)}")
    for s in SIDES:
        j = out_joints[s]
        print(s, {k: v.round(3).tolist() for k, v in j.items()})


def back_profile(p, arm, vregion):
    """Even out the back from the ribs to the seat: MakeHuman's waist is
    deeply hollow above a round seat, and a soldier leaning into the rifle
    showed the seat as a separate ball 6-8 cm behind the belt. The cloth fills
    the lumbar hollow and the seat comes in, so the curve runs on from the
    ribs through the sacrum."""
    x, y, z = p[:, 0], p[:, 1], p[:, 2]
    back = np.clip((z - 0.02) / 0.04, 0, 1) * ~arm * ((vregion == "jacket") | (vregion == "trousers"))
    seat = -0.012 * np.exp(-(((y - 0.87) / 0.05) ** 2))
    lumbar = 0.02 * np.exp(-(((y - 1.02) / 0.05) ** 2)) * np.exp(-((x / 0.16) ** 2))
    # The belt sits 3 cm proud of the seat, and the carrier's back panel as
    # much again above it: a shelf. The upper seat fills out to 1 cm under
    # the belt and tapers back to the seat over 13 cm, with a shallow dip
    # where the belt compresses it.
    taper = 0.026 * smoothstep((y - 0.79) / 0.13) * np.clip((1.0 - y) / 0.015, 0, 1)
    belt = -0.004 * np.exp(-(((y - 0.945) / 0.012) ** 2))
    under = (taper + belt) * np.exp(-((x / 0.2) ** 2))
    # The gluteal fold rises 3.5 cm over 10 cm towards the hip. Bring the
    # seat in 1.5 cm above it and fill the thigh out 1.5 cm below it so
    # the seat rounds diagonally into the thigh in a crouch.
    fold = 0.795 + 0.35 * np.clip(np.abs(x) - 0.02, 0, 0.1)
    cheek = np.exp(-(((np.abs(x) - 0.075) / 0.07) ** 2))
    gluteal = (-0.015 * np.exp(-(((y - fold - 0.045) / 0.035) ** 2))
               + 0.015 * np.exp(-(((y - fold + 0.025) / 0.035) ** 2))) * cheek
    out = np.zeros_like(p)
    out[:, 2] = back * (seat + lumbar + under + gluteal)
    return out


def inner_thigh(p, vregion):
    """Cloth volume at the inner thigh under the crotch. Spread prone, the
    bare inner thighs met the crotch in a narrow 3-4 cm crease. Up to 1.5 cm
    more cloth there, fading out over 8 cm down the thigh and stopping short
    of the other leg where they nearly touch."""
    x, y = p[:, 0], p[:, 1]
    near = np.exp(-(((np.abs(x) - 0.05) / 0.035) ** 2)) * np.exp(-(((y - 0.72) / 0.045) ** 2))
    room = np.clip(np.abs(x) - 0.004, 0, None)
    return (vregion == "trousers") * np.minimum(0.015 * near, room)


def crotch_back(p, vregion):
    """Fill the V between the thighs under the seat. Each thigh below the
    crotch is its own hull, so from behind they met the midline in a
    triangle 4 cm deep, which a spread prone leg opened into a hard crease.
    The cloth there comes out to 1-2 cm under the thighs either side,
    rounding across about 7 cm."""
    x, y, z = p[:, 0], p[:, 1], p[:, 2]
    trousers = vregion == "trousers"
    # How far back the thighs reach beside the midline, slice by slice.
    bins = np.arange(0.68, 0.84, 0.01)
    side = trousers & (np.abs(x) > 0.035) & (np.abs(x) < 0.06)
    edge = np.array([z[side & (np.abs(y - b) < 0.008)].max(initial=-1.0) for b in bins])
    ok = edge > -1.0
    level = np.interp(y, bins[ok], edge[ok])
    target = level - 0.012 - 0.25 * np.clip(0.045 - np.abs(x), 0, None)
    band = np.exp(-(((y - 0.765) / 0.028) ** 2))
    back = np.clip(z / 0.03, 0, 1) * (np.abs(x) < 0.045)
    return trousers * back * band * np.clip(target - z, 0, None)


def smoothstep(t):
    t = np.clip(t, 0, 1)
    return t * t * (3 - 2 * t)


def shape_sleeves(W, p, vregion, rest):
    """Keep the elbow hinge local and carry the shoulder over the deltoid.
    Preserve the seams and exchange weights only between neighbouring bones.
    The cloth over the point of the elbow gets up to 5 mm of extra ease."""
    jacket = vregion == "jacket"
    for s in SIDES:
        cap, upper, sleeve, fore = [
            KEEP.index(f"{bone}.{s}") for bone in ("clavicle", "upperarm01", "upperarm02", "lowerarm01")
        ]
        shoulder, elbow, wrist = [rest[f"{bone}.{s}"] for bone in ("upperarm01", "lowerarm01", "wrist")]

        # Follow the bisector of the bent rest sleeve. A 94 mm smoothstep
        # leaves about 68 mm between 5% and 95% forearm influence.
        along = (p - elbow) @ unit(wrist - shoulder)
        band = jacket & (W[:, sleeve] + W[:, fore] > 0) & (np.abs(along) < 0.16)
        total = W[band, sleeve] + W[band, fore]
        W[band, fore] = total * smoothstep(0.5 + (along[band] + 0.009) / 0.094)
        W[band, sleeve] = total - W[band, fore]

        # Slight ease over the olecranon. Taper along and around the
        # outside of the joint so the sleeve can straighten without a ridge.
        outside = unit(unit(elbow - shoulder) - unit(wrist - elbow))
        rel = p[band] - elbow
        extent = smoothstep((0.05 - np.abs(along[band])) / 0.045)
        extent *= smoothstep((rel @ outside - 0.006) / 0.045)
        p[band] += (0.005 * extent)[:, None] * outside

        # Across the cap keep the clavicle in the first part of the lift.
        # Avoid pulling the collar or the far side of the chest into it.
        down = (p - shoulder) @ unit(elbow - shoulder)
        arm = W[:, cap] + W[:, upper] + W[:, sleeve]
        band = jacket & (W[:, upper] > 0) & (W[:, cap] > 0) & (arm > 0.44)
        total = W[band, cap] + W[band, upper]
        blend = smoothstep((arm[band] - 0.44) / 0.14)
        lift = total * smoothstep((down[band] + 0.086) / 0.166)
        W[band, upper] += (lift - W[band, upper]) * blend
        W[band, cap] = total - W[band, upper]


def seat_band(W, p, vregion):
    """Spread the bend between the seat and the thigh. MakeHuman hands the
    seat from the pelvis to the thigh over about 8 cm just under the hip, so a
    crouch pinched the seat into an angular notch under the belt and prone
    legs notched the inner hip. Rocketbox's soldiers blend the back of the
    hip over about 16 cm: about 65% pelvis at the hip joint, 47% 8 cm below
    it and 8% 16 cm below, and their crotch midline stays 58% pelvis with
    the rest split between the thighs. Only the weights change; the joints
    stay where they are."""
    W = W.copy()
    x, y, z = p[:, 0], p[:, 1], p[:, 2]
    pelvis = [KEEP.index(b) for b in ("root", "spine05", "spine03", "spine01")]
    thighs = [KEEP.index(f"upperleg01.{s}") for s in SIDES]
    trousers = (vregion == "trousers").astype(float)
    below = PELVIS - y

    def share(blend, target, left):
        """Move each vertex's pelvis share `blend` of the way to `target`,
        scaling the pelvis bones and the rest of the body alike. A vertex
        with no thigh weight takes it on the thigh `left` of the way to
        the left one."""
        nonlocal W
        cur = W[:, pelvis].sum(1)
        new = cur + blend * (target - cur)
        rest = W.copy()
        rest[:, pelvis] = 0
        W[:, pelvis] *= np.where(cur > 1e-6, new / np.maximum(cur, 1e-6), 0)[:, None]
        W[:, pelvis[0]] += np.where(cur > 1e-6, 0, new)
        others = 1 - cur
        rest *= np.where(others > 1e-6, (1 - new) / np.maximum(others, 1e-6), 0)[:, None]
        rest[:, thighs[0]] += np.where(others > 1e-6, 0, (1 - new) * left)
        rest[:, thighs[1]] += np.where(others > 1e-6, 0, (1 - new) * (1 - left))
        rest[:, pelvis] = W[:, pelvis]
        W = rest

    left = (x < 0).astype(float)
    # The back of the hip, fading out at the sides and above the belt.
    depth = np.interp(below, [-0.12, -0.06, 0.0, 0.08, 0.16, 0.21], [1.0, 0.88, 0.65, 0.47, 0.08, 0.0])
    reach = np.clip((below + 0.14) / 0.04, 0, 1) * np.clip((0.26 - below) / 0.04, 0, 1)
    share(reach * np.clip(z / 0.04, 0, 1) * trousers, depth, left)
    # The crotch midline, split evenly across the thighs and blending into
    # them over 7 cm, so a leg spread prone rounds the crotch, not creases it.
    # It stops at the crotch: the inner thighs below it lie near the midline
    # too, and half-pinned to the pelvis they stayed behind as flaps when the
    # legs spread.
    midline = np.exp(-((x / 0.05) ** 2)) * np.clip((y - 0.715) / 0.03, 0, 1) * np.clip((0.83 - y) / 0.06, 0, 1)
    share(midline * trousers, 0.58, left)
    across = np.clip(0.5 - x / 0.08, 0, 1)
    thigh = W[:, thighs[0]] + W[:, thighs[1]]
    even = midline * trousers
    W[:, thighs[0]] += even * (thigh * across - W[:, thighs[0]])
    W[:, thighs[1]] += even * (thigh * (1 - across) - W[:, thighs[1]])
    return W / W.sum(1, keepdims=True)


# Seams on the body as planes y = a + b*z, bottom to top, fitted to where the
# MakeHuman weights put them. The waist and the collar dip at the front.
SEAMS = [
    ("cut", "trousers", 0.074, -0.205),  # boot top
    ("trousers", "jacket", 1.0, -0.12),  # belt line
    ("jacket", "neck", 1.406, 0.247),  # collar
    ("neck", "cut", 1.507, 0.861),  # under the jaw
]


# How far out from the neck's axis the neck reaches. The collar plane alone
# met the flat tops of the shoulders 10-14 cm out at the sides, so the neck
# ran down onto each shoulder in a point that the collar covered in a flat
# patch. Past this the jacket covers the shoulders, and the seam runs round
# the neck just under the collar line.
NECK_R = 0.08


def neck_out(p, rest):
    """Horizontal distance of points from the neck's axis."""
    axis = rest["neck01"]
    return np.hypot(p[:, 0] - axis[0], p[:, 2] - axis[2])


def classify(p, arm, base, rest):
    """Garment region of points: by height on the body, by distance past the
    wrist on the arms."""
    y, z = p[:, 1], p[:, 2]
    body = np.full(len(p), "cut", dtype=object)
    for _, upper, a, b in SEAMS:
        body[y >= a + b * z] = upper
    body[(body == "neck") & (neck_out(p, rest) > NECK_R)] = "jacket"
    along = cuff_along(p, rest)
    hand = along > 0
    if base is not None:
        hand |= (base == "glove") & (along > -0.004)
    out = np.where(arm, np.where(hand, "glove", "jacket"), body)
    return out.astype(str)


def cuff_along(p, rest):
    """Distance past the wrist along the forearm, using the nearer arm."""
    out = np.empty(len(p))
    for s, sign in zip(SIDES, (-1.0, 1.0)):
        e, w = rest[f"lowerarm01.{s}"], rest[f"wrist.{s}"]
        ax = (w - e) / np.linalg.norm(w - e)
        side = np.sign(p[:, 0]) == sign
        out[side] = (p[side] - w) @ ax
    return out


def round_cuffs(p, W, triangles, rest):
    """Turn a complete MakeHuman edge loop into the shared material seam.
    Snapping a zigzag cut through the quads left whole triangles in the
    wrist plane. Fit the two adjacent loops too, before splitting UVs."""
    cuff_radius = 0.0321
    for s, sign in zip(SIDES, (-1.0, 1.0)):
        wrist = rest[f"wrist.{s}"]
        axis = unit(wrist - rest[f"lowerarm01.{s}"])
        off = p - wrist
        depth = off @ axis
        # The pinned base's wrist loop is tilted towards the palm. Its
        # plane is 3 mm beyond the joint along this measured normal.
        along = off @ unit(np.array([sign * 0.25, -0.64, -0.73])) - 0.003
        near = np.linalg.norm(off, axis=1) < 0.05
        edge = near & (np.abs(along) < 0.002)
        faces = triangles[edge[triangles].any(1)]
        band = np.unique(faces)
        sleeve = band[along[band] < -0.002]
        glove = band[along[band] > 0.002]
        seam = band[edge[band]]
        assert len(seam) == len(sleeve) == len(glove) == 20
        assert not edge[faces].all(1).any(), "triangle flattened into the cuff plane"

        # Taper the inside of the glove into the heel of the hand. Keep
        # the thumb's wider base intact. Leave a tenth of a millimetre
        # for rounding of the bind joints in skeleton_rest.rs so the
        # narrow-spot fallback in skin.rs has nothing left to push out.
        palm = near & (depth > 0.005) & (depth < 0.023)
        palm[band] = False
        radial = off[palm] - depth[palm, None] * axis
        radius = np.linalg.norm(radial, axis=1)
        fill = np.maximum(cuff_radius - 0.30 * depth[palm] - radius, 0.0)
        p[palm] += fill[:, None] * unit(radial)

        # One blend per loop keeps it planar when the palm turns up.
        # Roll the sleeve edge in over the glove. Leave the loose
        # forearm and the grip beyond these rows alone.
        fore, hand = [KEEP.index(f"{bone}.{s}") for bone in ("lowerarm02", "wrist")]
        for row, at, radius, share in (
            (sleeve, -0.0055, 0.0355, 0.34),
            (seam, 0.0, cuff_radius, 0.45),
            (glove, 0.005, 0.031, 0.56),
        ):
            radial = unit(off[row] - depth[row, None] * axis)
            p[row] = wrist + at * axis + radius * radial
            W[row] = 0.0
            W[row, fore] = 1.0 - share
            W[row, hand] = share

        # A reversed triangle shows as a dark wedge even on a round seam.
        a, b, c = p[faces].transpose(1, 0, 2)
        normal = np.cross(b - a, c - a)
        outward = off[faces].mean(1) - depth[faces].mean(1)[:, None] * axis
        assert ((normal * outward).sum(1) > 0).all(), f"folded cuff on {s}"


# How far above the collar plane a jacket/neck seam vertex still moves onto it.
SNAP = 0.006


def snap_seams(p, tri_v, fregion, tri_arm):
    """Move shared body vertices onto the collar and waist planes."""
    seen = [set() for _ in range(len(p))]
    family = np.zeros(len(p), dtype=bool)
    for vs, r, a in zip(tri_v, fregion, tri_arm):
        for v in vs:
            seen[v].add(r)
            family[v] |= a
    planes = {frozenset((lo, hi)): (a, b) for lo, hi, a, b in SEAMS}
    p = p.copy()
    for v, rs in enumerate(seen):
        if len(rs) != 2:
            continue
        if not family[v] and frozenset(rs) in planes:
            a, b = planes[frozenset(rs)]
            # Only where the seam is the plane, not where the jacket meets
            # the neck round its side at NECK_R.
            if rs == {"jacket", "neck"} and p[v, 1] - (a + b * p[v, 2]) > SNAP:
                continue
            p[v, 1] = a + b * p[v, 2]
    return p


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
        out += knee_back(p, vregion, rest, s, rng) + boot_gather(p, vregion, rest, s, rng)
    return out


def knee_back(p, vregion, rest, s, rng):
    """Two or three diagonal folds across the back of the knee, about 1.5 cm
    from crest to trough, where the trouser leg compresses as the knee
    bends. They are in the rest shape, so a straight leg shows them too,
    shallower as the skin stretches them."""
    hip, knee, ankle = rest[f"upperleg01.{s}"], rest[f"lowerleg01.{s}"], rest[f"foot.{s}"]
    axis = unit(ankle - hip)
    along = (p - knee) @ axis
    radial = p - knee - np.outer(along, axis)
    back = unit(reject(np.array([0, 0, 1.0]), axis))
    out_side = unit(np.cross(axis, back)) * (1 if s == "L" else -1)
    r = np.linalg.norm(radial, axis=1)
    behind = np.clip((radial @ back) / np.maximum(r, 1e-6), 0, 1) * (r < 0.1)
    # Slanting down and out, so the folds read as cloth, not a ring.
    slant = along + 0.45 * (radial @ out_side)
    wave = np.sin(2 * np.pi * slant / 0.034 + rng.uniform(0, 2 * np.pi))
    fall = np.clip(1 - np.abs(along + 0.005) / 0.055, 0, 1) ** 1.2
    return (vregion == "trousers") * behind * fall * 0.008 * wave


# The pose-space corrective shapes (plan 3.2, Lewis et al. 2000), per
# region in the order src/skin.rs `CORRECTIVES` drives them, left side first.
SHAPES = {
    "trousers": ["kneeFold.L", "kneeFold.R", "seat.L", "seat.R"],
    "jacket": ["deltoid.L", "deltoid.R"],
}


def correctives(p, normals, vregion, rest):
    """Rest-space offsets that skin.rs fades in with the joint angles: at
    full weight the trousers gather in two or three diagonal folds behind a
    bent knee, the seat keeps its round over a deeply flexed hip, and the
    jacket's shoulder contour follows a raised arm. Linear skinning alone
    hollows the back of the knee, flattens the seat and dents the top of the
    shoulder there. Returns {name: offsets per vertex}."""
    out = {}
    rng = np.random.default_rng(11)
    trousers = (vregion == "trousers")[:, None]
    jacket = (vregion == "jacket")[:, None]
    for s, sign in zip(SIDES, (-1.0, 1.0)):
        # Knee: folds 1.2 cm from crest to trough, puffed out 6 mm on
        # average, slanting down and out across the back of the knee.
        hip, knee, ankle = rest[f"upperleg01.{s}"], rest[f"lowerleg01.{s}"], rest[f"foot.{s}"]
        axis = unit(ankle - hip)
        along = (p - knee) @ axis
        radial = p - knee - np.outer(along, axis)
        back = unit(reject(np.array([0, 0, 1.0]), axis))
        out_side = unit(np.cross(axis, back)) * (1 if s == "L" else -1)
        r = np.linalg.norm(radial, axis=1)
        behind = smoothstep(((radial @ back) / np.maximum(r, 1e-6) + 0.3) / 0.8) * (r < 0.1)
        slant = along - 0.5 * (radial @ out_side)
        wave = np.sin(2 * np.pi * slant / 0.036 + rng.uniform(0, 2 * np.pi))
        fall = smoothstep(1 - np.abs(along + 0.005) / 0.06)
        out[f"kneeFold.{s}"] = trousers * normals * (behind * fall * 0.006 * (1 + wave))[:, None]
        # Seat: 2 cm out from the hip joint behind it, on its own side of
        # the cleft, from the belt to the top of the thigh.
        rel = p - hip
        side = smoothstep(p[:, 0] * sign / 0.03)
        rear = smoothstep((rel[:, 2] - 0.01) / 0.06)
        height = smoothstep((rel[:, 1] + 0.2) / 0.08) * smoothstep((0.1 - rel[:, 1]) / 0.06)
        seat = side * rear * height
        away = unit(rel * np.array([0.6, 1.0, 1.0]) + np.array([0, -0.03, 0.02]))
        out[f"seat.{s}"] = trousers * away * (0.02 * seat)[:, None]
        # Deltoid: the cap of the shoulder 2.5 cm up and out within 5 cm
        # of the joint, fading out by 13 cm and stopping short of the collar
        # and the armpit.
        shoulder = rest[f"upperarm01.{s}"]
        rel = p - shoulder
        d = np.linalg.norm(rel, axis=1)
        cap = smoothstep((0.13 - d) / 0.08) * smoothstep((rel[:, 1] + 0.04) / 0.05)
        cap *= smoothstep((p[:, 0] * sign - 0.11) / 0.04)
        lift = unit(np.array([sign * 0.6, 0.8, 0.0]))
        out[f"deltoid.{s}"] = jacket * lift * (0.025 * cap)[:, None]
    return out


def boot_gather(p, vregion, rest, s, rng):
    """Trousers stacking on the boot collar: 2-3 cm of uneven fullness in
    the band above it, more on one side of each leg than the other, tapered
    into the collar below."""
    knee, ankle = rest[f"lowerleg01.{s}"], rest[f"foot.{s}"]
    axis = unit(ankle - knee)
    along = (p - ankle) @ -axis
    radial = p - ankle + np.outer(along, axis)
    angle = np.arctan2(radial[:, 0], radial[:, 2])
    phase = rng.uniform(0, 2 * np.pi)
    lumpy = 0.6 + 0.4 * np.sin(angle + phase) + 0.25 * np.sin(3 * angle + 2 * phase)
    band = smoothstep((along - 0.11) / 0.04) * (1 - smoothstep((along - 0.2) / 0.08))
    ripple = 0.7 + 0.3 * np.sin(2 * np.pi * along / 0.035 + 1.3 * np.sin(2 * angle + phase))
    close = np.linalg.norm(radial, axis=1) < 0.1
    return (vregion == "trousers") * close * 0.024 * band * lumpy * ripple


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


CROTCH = 0.80


def hull_out(p, mask, step=0.01):
    """Push points out to the convex hull of their horizontal slice, the torso
    as one slice and the legs below the crotch apart."""
    out = p.copy()
    idx = np.nonzero(mask)[0]
    for y0 in np.arange(p[idx, 1].min(), p[idx, 1].max() + step, step):
        near = idx[np.abs(p[idx, 1] - y0) <= step]
        mine = near[np.abs(p[near, 1] - y0) <= step / 2]
        if len(mine) == 0:
            continue
        groups = [near]
        if y0 < CROTCH:
            groups = [near[p[near, 0] < 0], near[p[near, 0] >= 0]]
        for g in groups:
            g_mine = np.intersect1d(g, mine)
            if len(g) < 3 or len(g_mine) == 0:
                continue
            hull = convex_hull(p[g][:, [0, 2]])
            c = p[g][:, [0, 2]].mean(0)
            for v in g_mine:
                d = p[v, [0, 2]] - c
                r = np.linalg.norm(d)
                if r < 1e-6:
                    continue
                reach = ray_to_polygon(c, d / r, hull)
                if reach > r:
                    out[v, [0, 2]] = c + d / r * reach
    return out


def convex_hull(pts):
    pts = sorted(map(tuple, pts))
    cross = lambda o, a, b: (a[0] - o[0]) * (b[1] - o[1]) - (a[1] - o[1]) * (b[0] - o[0])
    lower, upper = [], []
    for q in pts:
        while len(lower) >= 2 and cross(lower[-2], lower[-1], q) <= 0:
            lower.pop()
        lower.append(q)
    for q in reversed(pts):
        while len(upper) >= 2 and cross(upper[-2], upper[-1], q) <= 0:
            upper.pop()
        upper.append(q)
    return np.array(lower[:-1] + upper[:-1])


def ray_to_polygon(c, d, poly):
    """Distance from c along unit d to the polygon around it."""
    a, b = poly, np.roll(poly, -1, 0)
    e = b - a
    denom = d[0] * e[:, 1] - d[1] * e[:, 0]
    w = a - c
    with np.errstate(divide="ignore", invalid="ignore"):
        t = (w[:, 0] * e[:, 1] - w[:, 1] * e[:, 0]) / denom
        u = (w[:, 0] * d[1] - w[:, 1] * d[0]) / denom
    ok = (np.abs(denom) > 1e-12) & (t >= 0) & (u >= 0) & (u <= 1)
    return t[ok].max() if ok.any() else 0.0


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


def write_glb(pos, uvs, tris, fregion, W, rest, shapes):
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
        P, T, J, WW, I, V = [], [], [], [], [], []
        for (vs, ts), fr in zip(tris, fregion):
            if fr != r:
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
                    V.append(v)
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
        mesh = {"name": r, "primitives": [prim]}
        if r in SHAPES:
            prim["targets"] = [{"POSITION": add(shapes[n][V].astype(np.float32), 34962)} for n in SHAPES[r]]
            mesh["weights"] = [0.0] * len(SHAPES[r])
            mesh["extras"] = {"targetNames": SHAPES[r]}
        meshes.append(mesh)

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
