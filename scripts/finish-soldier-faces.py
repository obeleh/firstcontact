#!/usr/bin/env python3
"""Finish the scanned heads and field kit after the mouth, jaw and eyelid passes.

    uv run -q --no-project --with numpy --with scipy --with pillow python scripts/finish-soldier-faces.py

Run on assets/kit/torso.glb. Head coordinates below are local metres,
forward along -Z. Reuse the fitted ICT geometry and the scan's own shapes.
"""

import importlib.util
from pathlib import Path

import numpy as np

ROOT = Path(__file__).resolve().parent.parent
spec = importlib.util.spec_from_file_location("teeth", ROOT / "scripts/shape-teeth.py")
teeth = importlib.util.module_from_spec(spec)
spec.loader.exec_module(teeth)
arkit = teeth.arkit
MODEL = ROOT / "assets/kit/torso.glb"


def smooth(t):
    t = np.clip(t, 0, 1)
    return t * t * (3 - 2 * t)


def update_bounds(glb, part):
    index = part["attributes"]["POSITION"]
    pos = glb.view(index)
    glb.doc["accessors"][index].update(min=pos.min(0).tolist(), max=pos.max(0).tolist())


def inner_cheek(glb, bag):
    # A three-quarter view looks along the inside of the far cheek.
    # Roll it in between the two arches, fading into the back of the
    # mouth. Keep the throat dark but let the cheek meet the tongue.
    pos = glb.view(bag["attributes"]["POSITION"]).astype(float)
    x, y, z = pos.T
    side = smooth((np.abs(x) - 0.012) / 0.010)
    fold = side * smooth((z + 0.118) / 0.021) * smooth((-z - 0.070) / 0.015)
    x -= np.sign(x) * 0.0035 * fold * np.exp(-((y - 0.589) / 0.009) ** 2)
    tris = glb.view(bag["indices"]).reshape(-1, 3).copy()
    glb.view(bag["attributes"]["POSITION"])[:] = pos
    glb.view(bag["attributes"]["NORMAL"])[:] = arkit.vertex_normals(pos, tris)

    update_bounds(glb, bag)
    material = glb.doc["materials"][bag["material"]]["pbrMetallicRoughness"]
    dark = np.array(material["baseColorFactor"][:3])
    flesh = np.array([0.24, 0.059, 0.052])
    weight = side * (0.65 + 0.35 * smooth((-z - 0.076) / 0.025))
    colors = dark + weight[:, None] * (flesh - dark)
    material["baseColorFactor"] = [1, 1, 1, 1]
    bag["attributes"]["COLOR_0"] = glb.append(colors.astype(np.float32), 34962, "VEC3")


def lower_incisors(glb, enamel):
    # Move whole teeth. The lateral incisors are just inside the canines
    # already recessed by shape-teeth. Sink their edges into the lower lip.
    pos = glb.view(enamel["attributes"]["POSITION"])
    tris = glb.view(enamel["indices"]).reshape(-1, 3)
    jaw = teeth.sparse(glb, enamel["targets"][0]["POSITION"])
    edges = np.concatenate([tris[:, :2], tris[:, 1:]])
    graph = teeth.coo_matrix((np.ones(len(edges)), edges.T), shape=(len(pos), len(pos)))
    count, labels = teeth.connected_components(graph, directed=False)
    for i in range(count):
        tooth = labels == i
        x = abs(pos[tooth, 0].mean())
        if 0.006 < x < 0.010 and jaw[tooth, 1].mean() < -0.010:
            pos[tooth] += [0, -0.002, 0.003]
    update_bounds(glb, enamel)


def smile(glb, head):
    # Both sides of the contact line must rise together. Round the centre
    # over ~18 mm, carrying the painted moustache up with the upper lip.
    part, = head["primitives"]
    pos = glb.view(part["attributes"]["POSITION"]).astype(float)
    x, y, z = pos.T
    lip = smooth((y - 0.578) / 0.012) * smooth((0.613 - y) / 0.012)
    lift = 0.0015 * lip * smooth((-z - 0.119) / 0.014) * np.exp(-(x / 0.010) ** 2)
    for side in ("Left", "Right"):
        index = head["extras"]["targetNames"].index("mouthSmile" + side)
        target = part["targets"][index]
        delta = teeth.sparse(glb, target["POSITION"])
        delta[:, 1] += lift
        target["POSITION"] = arkit.append_sparse(glb, delta)


def attention(glb, head):
    # The leading brow and zygomatic pad lift together. Keep the two
    # correctives before the ARKit suffix. Neither touches a lid vertex.
    part, = head["primitives"]
    x, y, z = glb.view(part["attributes"]["POSITION"]).astype(float).T
    for side, sign in (("Left", -1), ("Right", 1)):
        lateral = x * sign
        brow = smooth((y - 0.659) / 0.010) * smooth((0.692 - y) / 0.020)
        cheek = smooth((y - 0.595) / 0.025) * smooth((0.635 - y) / 0.013)
        weight = smooth((lateral - 0.010) / 0.021) * smooth((0.070 - lateral) / 0.026)
        weight *= smooth((-z - 0.085) / 0.030)
        delta = np.column_stack((
            sign * 0.0004 * cheek,
            0.0026 * brow + 0.0021 * cheek,
            -0.0008 * cheek,
        )) * weight[:, None]
        index = head["extras"]["targetNames"].index("eyeBlinkLeft")
        head["extras"]["targetNames"].insert(index, "attention" + side)
        head["weights"].insert(index, 0.)
        part["targets"].insert(index, {"POSITION": arkit.append_sparse(glb, delta)})


def profile(glb, head):
    # The restored scan puts the chin 15.7 mm behind the tip. The
    # military profiles span 17-21 mm. Lengthen the short tip and give
    # the lips some relief, keeping the jaw hinge and cheek volume.
    part, = head["primitives"]
    pos = glb.view(part["attributes"]["POSITION"]).astype(float)
    x, y, z = pos.T
    tip = smooth((-z - 0.133) / 0.021) * smooth((0.022 - np.abs(x)) / 0.017)
    tip *= smooth((y - 0.601) / 0.019) * smooth((0.644 - y) / 0.018)
    lips = smooth((-z - 0.132) / 0.012) * smooth((0.031 - np.abs(x)) / 0.020)
    lips *= smooth((y - 0.569) / 0.014) * smooth((0.611 - y) / 0.012)
    new = pos.copy()
    new[:, 1] -= 0.0035 * tip
    new[:, 2] -= 0.0036 * tip + 0.0016 * lips
    tris = glb.view(part["indices"]).reshape(-1, 3)
    normals = glb.view(part["attributes"]["NORMAL"])
    change = arkit.vertex_normals(new, tris) - arkit.vertex_normals(pos, tris)
    moved = np.linalg.norm(change, axis=1) > 1e-6
    adjusted = normals[moved] + change[moved]
    normals[moved] = adjusted / np.linalg.norm(adjusted, axis=1, keepdims=True)
    index = part["attributes"]["POSITION"]
    glb.view(index)[:] = new
    update_bounds(glb, part)


def hairline(glb, head):
    """Bake the fine roots into the scan so subpixel hairs filter in motion."""
    import io

    from PIL import Image
    from scipy.interpolate import LinearNDInterpolator
    from scipy.ndimage import gaussian_filter

    doc = glb.doc
    attrs = head["attributes"]
    base = doc["materials"][head["material"]]["pbrMetallicRoughness"]["baseColorTexture"]
    image = doc["images"][doc["textures"][base["index"]]["source"]]
    view = doc["bufferViews"][image["bufferView"]]
    start = view["byteOffset"]
    rgb = np.array(Image.open(io.BytesIO(glb.bin[start:start + view["byteLength"]])))
    h, w, _ = rgb.shape

    # Height at the edge of the existing crop, left temple to right.
    x, y, z = glb.view(attrs["POSITION"]).astype(float).T
    angle = np.degrees(np.arctan2(x, -z - 0.029))
    front = (y > 0.660) & (y < 0.750) & (np.abs(angle) < 70)
    tex = doc["accessors"][attrs["TEXCOORD_0"]]
    view = doc["bufferViews"][tex["bufferView"]]
    offset = view.get("byteOffset", 0) + tex.get("byteOffset", 0)
    uv = np.frombuffer(glb.bin, np.float32, 2 * len(x), offset).reshape(-1, 2).copy()
    to_head = LinearNDInterpolator(uv[front], np.c_[angle, y * 1000][front], fill_value=0)
    rows, cols = np.mgrid[:h // 4, :w]
    az, height = to_head((cols + 0.5) / w, (rows + 0.5) / h).transpose(2, 0, 1)
    edge = np.interp(az,
                     [-50, -44, -36, -25, -8, 0, 10, 26, 36, 44, 50],
                     [678, 702, 713, 716, 711, 713, 714, 722, 717, 703, 679])
    # Stagger the root heights by clump, then vary individual fibres in
    # the direction of growth. Keep the detail of the underlying forehead.
    rng = np.random.default_rng(515)

    def noise(scale):
        field = gaussian_filter(rng.normal(size=az.shape), scale)
        return field / field.std()

    offset = height - edge + 1.8 * noise((9, 5))
    fibres = noise((4, 0.65))
    coverage = smooth((offset + 10 + 2.2 * fibres) / 8)
    mask = smooth((50 - np.abs(az)) / 9) * smooth((height - 680) / 12)
    mask *= smooth((height - edge + 19) / 7) * smooth((edge + 6 - height) / 5)
    patch = rgb[:h // 4]
    skin = patch * [1.09, 0.99, 0.93]
    hair = (1 + 0.13 * noise((4, 0.55)))[..., None] * [65, 63, 61]
    color = skin + coverage[..., None] * (hair - skin)
    patch[:] = np.clip(np.rint(patch + mask[..., None] * (color - patch)), 0, 255)
    # Lossless to leave every texel outside the hairline unchanged.
    out = io.BytesIO()
    Image.fromarray(rgb).save(out, "PNG")
    blob = out.getvalue()
    image.update(mimeType="image/png", bufferView=len(doc["bufferViews"]))
    doc["bufferViews"].append({"buffer": 0, "byteOffset": len(glb.bin), "byteLength": len(blob)})
    glb.bin.extend(blob)


def cable(glb, hardware):
    # The scan flares out beneath the ear. Sweep the lead over the flare
    # before turning it down inside the knit instead of entering the neck.
    pos = glb.view(hardware["attributes"]["POSITION"])
    x, y, z = pos.T
    arc = smooth((0.594 - y) / 0.034)
    tuck = smooth((0.498 - y) / 0.019)
    x += np.sign(x) * (0.018 * arc - 0.024 * tuck)
    z -= 0.012 * arc
    y -= 0.014 * tuck
    update_bounds(glb, hardware)


def high_load(glb, pack):
    # The rifleman and veteran share the same position and normal buffers.
    # Give only the veteran a higher, tapered load. The bottom straps stay
    # planted on the carrier and the handle and radio socket stay fixed.
    attrs = pack["attributes"]
    pos = glb.view(attrs["POSITION"]).astype(float)
    _, y, z = pos.T
    rear = smooth((z - 0.099) / 0.076)
    # A shallow taper puts the broadest part at the shoulder blades.
    # Keep the rear panel and MOLLE rows on the same sloping plane.
    below = np.clip((0.407 - y) / 0.215, 0, 1)
    new = pos.copy()
    taper = smooth((z - 0.130) / 0.064) * smooth((0.414 - y) / 0.058)
    new[:, 0] *= 1 + (0.32 - 0.56 * below) * taper
    new[:, 1] += 0.041 * below * rear
    new[:, 2] -= 0.036 * below * rear
    tris = glb.view(pack["indices"]).reshape(-1, 3).copy()
    normals = glb.view(attrs["NORMAL"]).astype(float)
    normals += arkit.vertex_normals(new, tris) - arkit.vertex_normals(pos, tris)
    normals /= np.maximum(1e-8, np.linalg.norm(normals, axis=1, keepdims=True))
    attrs["POSITION"] = glb.append(new.astype(np.float32), 34962, "VEC3")
    attrs["NORMAL"] = glb.append(normals.astype(np.float32), 34962, "VEC3")


def main():
    glb = arkit.cars.Glb(MODEL)
    meshes = {n["name"]: glb.doc["meshes"][n["mesh"]] for n in glb.doc["nodes"] if "mesh" in n}
    for name in teeth.MOUTHS:
        mouth = meshes[name]
        if not mouth["extras"].get("innerCheek"):
            inner_cheek(glb, mouth["primitives"][0])
            mouth["extras"]["innerCheek"] = True
    rifleman = meshes["face1 mouth"]
    if not rifleman["extras"].get("lowerIncisors"):
        lower_incisors(glb, rifleman["primitives"][2])
        rifleman["extras"]["lowerIncisors"] = True
    head = meshes["Veteran head"]
    if not head["extras"].get("roundedSmile"):
        smile(glb, head)
        head["extras"]["roundedSmile"] = True
    if "attentionLeft" not in head["extras"]["targetNames"]:
        attention(glb, head)
    if not head["extras"].get("profileTip"):
        profile(glb, head)
        head["extras"]["profileTip"] = True
    groom = meshes["Veteran crop and field receiver"]
    if not groom["extras"].get("templeWisps"):
        _, hardware = groom["primitives"]
        hairline(glb, head["primitives"][0])
        cable(glb, hardware)
        groom["extras"]["templeWisps"] = True
    pack = meshes["Veteran 18"]
    if not pack.setdefault("extras", {}).get("highLoad"):
        high_load(glb, pack["primitives"][0])
        pack["extras"]["highLoad"] = True
    arkit.compact(glb)
    glb.save(MODEL)


if __name__ == "__main__":
    main()
