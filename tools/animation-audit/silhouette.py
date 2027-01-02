"""Orthographic skin and damage masks in the recorded camera axes, in mm."""

import json
import struct

import cv2
import numpy as np


class Kit:
    """Read the fixed project's embedded, dense position/weight/index streams."""

    def __init__(self, path):
        self.data = path.read_bytes()
        length = struct.unpack_from("<I", self.data, 12)[0]
        self.start = 28 + length
        self.doc = json.loads(self.data[20 : self.start - 8])
        self.nodes = {n.get("name"): n for n in self.doc["nodes"]}

    def array(self, index):
        a = self.doc["accessors"][index]
        view = self.doc["bufferViews"][a["bufferView"]]
        dtype = {5121: "u1", 5123: "<u2", 5125: "<u4", 5126: "<f4"}[a["componentType"]]
        width = {"SCALAR": 1, "VEC3": 3, "VEC4": 4, "MAT4": 16}[a["type"]]
        if "sparse" in a or "byteStride" in view or a.get("normalized"):
            raise ValueError("Unexpected kit accessor")
        offset = self.start + view.get("byteOffset", 0) + a.get("byteOffset", 0)
        return np.frombuffer(self.data, dtype, a["count"] * width, offset).reshape(
            -1, width
        )

    def mesh(self, name):
        node = self.nodes[name]
        [part] = self.doc["meshes"][node["mesh"]]["primitives"]
        pos = self.array(part["attributes"]["POSITION"])
        if "rotation" in node or "matrix" in node:
            raise ValueError("Unexpected kit transform")
        pos = pos * node.get("scale", 1) + node.get("translation", 0)
        return pos, self.array(part["indices"]).reshape(-1, 3), part


def rotation(q):
    x, y, z, w = q
    a = np.array([[0, -z, y], [z, 0, -x], [-y, x, 0]])
    return np.eye(3) + 2 * (w * a + a @ a)


def transform(vertices, pose):
    at, q = pose
    return vertices @ rotation(q).T + at


def correctives(bones):
    # skin::corrective_weights, left and right for each pair.
    def angle(a, b):
        return np.degrees(np.arctan2(np.linalg.norm(np.cross(a, b)), a @ b))

    knees, seat, shoulders = [], [], []
    for side in (".L", ".R"):

        def at(key):
            return np.array(bones[key + side][0])

        thigh = at("lowerleg01") - at("upperleg01")
        shin = at("foot") - at("lowerleg01")
        knees.append((angle(thigh, shin) - 15) / 95)
        x, y, z = thigh @ rotation(bones["root"][1])
        seat.append((np.degrees(np.arctan2(-z, -y)) - 45) / 55)
        arm = at("lowerarm01") - at("upperarm01")
        down = -rotation(bones["spine01"][1])[:, 1]
        shoulders.append((angle(arm, down) - 50) / 50)
    return np.clip([*knees, *seat, *shoulders], 0, 1)


def boot_shapes(pos):
    # Evaluate the same linear morph basis as skin::bind_boot once per GLB.
    ball = pos - [0, -0.066, -0.13]
    leather = np.clip(ball[:, 1] / 0.05, 0, 1)
    back = 0.016 + 0.012 * leather

    def smooth(t):
        t = np.clip(t, 0, 1)
        return t * t * (3 - 2 * t)

    toe = smooth((back - ball[:, 2]) / (back + 0.012 * leather))
    below = 0.126 - pos[:, 1]
    shaft = np.where(
        below < 0.08,
        1 - 0.1 * np.maximum(0, below) / 0.08,
        0.9 * smooth(1 - (below - 0.08) / 0.05) * smooth((pos[:, 2] + 0.14) / 0.04),
    )
    shapes = []
    for v, share, axis, count in [
        (ball, toe, 0, 6),
        (pos, shaft, 0, 6),
        (pos, shaft, 2, 2),
    ]:
        for i in range(1, count + 1):
            v = np.cross(np.eye(3)[axis], v) * (share / i)[:, None]
            shapes.append(v)
    return np.array(shapes)


class Model:
    def __init__(self, kit):
        body = Kit(kit / "soldier.glb")
        [skin] = body.doc["skins"]
        self.names = [body.doc["nodes"][i]["name"] for i in skin["joints"]]
        self.bind = (
            body.array(skin["inverseBindMatrices"]).reshape(-1, 4, 4).transpose(0, 2, 1)
        )
        self.parts = {}
        for name in ("jacket", "trousers", "glove", "neck"):
            pos, tri, part = body.mesh(name)
            a = part["attributes"]
            blend = [body.array(t["POSITION"]) for t in part.get("targets", [])]
            self.parts[name] = (
                pos,
                tri,
                body.array(a["JOINTS_0"]),
                body.array(a["WEIGHTS_0"]),
                blend,
            )
        heads = Kit(kit / "torso.glb")
        self.heads = [heads.mesh(name)[0] for name in ("face1", "Veteran head")]
        boot = Kit(kit / "shin.glb")
        self.boots = []
        for name in ("shin_493e32", "shin_272821"):
            pos, tri, _ = boot.mesh(name)
            self.boots.append((pos, tri, boot_shapes(pos)))

    def surfaces(self, row):
        detail = row["agreement"]
        bones = detail["bones"]
        shape = correctives(bones)
        matrices = (
            np.array(
                [
                    np.column_stack((rotation(bones[name][1]), bones[name][0]))
                    for name in self.names
                ]
            )
            @ self.bind
        )
        for name, (pos, tri, joints, weights, blend) in self.parts.items():
            if blend:
                values = shape[:4] if name == "trousers" else shape[4:]
                pos = pos + sum(
                    w * delta for w, delta in zip(values, blend, strict=True)
                )
            # Blend bone matrices, then transform the corrected rest mesh.
            skin = np.einsum("ni,nijk->njk", weights, matrices[joints])
            vertices = np.einsum("nij,nj->ni", skin[:, :, :3], pos) + skin[:, :, 3]
            yield name, vertices, tri
        yield "head", transform(self.heads[row["veteran"]], detail["head"]), None
        for side, (pose, weights) in zip("LR", row["contacts"]["boot"], strict=True):
            for pos, tri, basis in self.boots:
                offset = np.einsum("i,ijk->jk", weights, basis)
                yield "boot." + side, transform(pos + offset, pose), tri

    def masks(self, row, mm=2):
        axes = rotation(row["camera"]["pose"][1])[:, :2] * [1000 / mm, -1000 / mm]
        origin, q = row["root"]
        local = np.array(row["agreement"]["scale"])[:, None] * (rotation(q).T @ axes)
        parts = [(name, pts @ local, tri) for name, pts, tri in self.surfaces(row)]
        capsules = []
        for region, right, a, b, radius in row["agreement"]["capsules"]:
            if region in ("UpperArm", "Forearm", "Thigh", "Shin"):
                region += ".R" if right else ".L"
            xy = (np.array([a, b]) - origin) @ axes
            capsules.append((region, xy, radius * 1000 / mm))
        if len(capsules) != 18:
            raise ValueError("Expected 18 damage volumes")
        points = np.vstack([v for _, v, _ in parts] + [v for _, v, _ in capsules])
        pad = max(r for _, _, r in capsules) + 3
        low = np.floor(points.min(axis=0) - pad)
        size = np.ceil(points.max(axis=0) + pad - low).astype(int)
        if max(size) > 4000:
            raise ValueError("Implausible projection extent")
        drawn, hit = (np.zeros(size[::-1], np.uint8) for _ in range(2))
        for i, (_, xy, tri) in enumerate(parts, 1):
            pixels = np.rint(xy - low).astype(np.int32)
            if tri is None:
                # The rigid scan's outer profile, without hair, helmet or expression.
                cv2.fillConvexPoly(drawn, cv2.convexHull(pixels), i)
            else:
                for t in pixels[tri]:
                    cv2.fillConvexPoly(drawn, t, i)
        for i, (_, xy, r) in enumerate(capsules, 1):
            a, b = np.rint(xy - low).astype(np.int32)
            cv2.line(hit, a, b, i, 2 * round(r))
        return drawn, hit, [p[0] for p in parts], [c[0] for c in capsules]


def residuals(drawn, hit, surfaces, regions, mm=2):
    """Both directed filled-set Hausdorff distances, also catching internal holes."""

    def outside(a, b, labels):
        if not a.any() or not b.any():
            raise ValueError("Empty silhouette")
        d = cv2.distanceTransform(
            (b == 0).astype(np.uint8), cv2.DIST_L2, cv2.DIST_MASK_PRECISE
        )
        d[a == 0] = 0
        _, peak, _, (x, y) = cv2.minMaxLoc(d)
        return {
            "mm": peak * mm,
            "part": labels[a[y, x] - 1] if peak else None,
            "xy": [x, y],
        }

    return {
        "outside": outside(drawn, hit, surfaces),
        "excess": outside(hit, drawn, regions),
        "iou": np.count_nonzero((drawn > 0) & (hit > 0))
        / np.count_nonzero(drawn | hit),
    }
