"""Shapes, painted finishes and texture baking shared by the weapon models."""

import argparse
import json
import math
import struct
import sys
import tempfile
from pathlib import Path

sys.path.insert(0, str(Path(__file__).parent))
import vehicle_kit as kit  # noqa: E402  (loads bpy, which brings mathutils)
import bmesh  # noqa: E402
import bpy  # noqa: E402
import numpy as np  # noqa: E402
from mathutils import Matrix, Vector  # noqa: E402
from PIL import Image  # noqa: E402

KIT = Path(__file__).parent.parent / "assets" / "kit"
FINISH = {}
CAMO = {}  # finish name: (four colours, pattern scale)
COAT = {}  # finish name: the surface the game may repaint; the rest stays as baked
MATS = {}
DUST = [0.22]  # how much dust lies on everything


def linear(rgb):
    return [((c / 255 + 0.055) / 1.055) ** 2.4 for c in ((rgb >> 16) & 255, (rgb >> 8) & 255, rgb & 255)]


def tag(obj, detail=1.0):
    """Texture sharpness of a part compared with the rest."""
    obj["detail"] = detail
    return obj


def turned(profile, mat, at=(0, 0), axis="z", sides=48, closed=False, smooth=35, detail=1.0):
    """Turns (distance along the axis, radius) points about an axis at `at`."""
    place = {
        "z": lambda c, s, r, d: (at[0] + s * r, at[1] + c * r, d),
        "x": lambda c, s, r, d: (d, at[0] + c * r, at[1] + s * r),
        "y": lambda c, s, r, d: (at[0] + s * r, d, at[1] + c * r),
    }[axis]
    verts, faces = [], []
    for d, r in profile:
        for k in range(sides):
            t = math.tau * k / sides
            verts.append(place(math.cos(t), math.sin(t), r, d))
    n = len(profile)
    for i in range(n if closed else n - 1):
        j = (i + 1) % n
        for k in range(sides):
            m = (k + 1) % sides
            faces.append((i * sides + k, i * sides + m, j * sides + m, j * sides + k))
    if not closed:
        faces += [tuple(i * sides + k for k in range(sides)) for i in (0, n - 1) if profile[i][1] > 1e-5]
    return tag(kit.add("turned", verts, faces, MATS[mat], smooth), detail)


def pipe(outer, inner, mat, detail=1.0, **kw):
    """A hollow body: an outer profile and the bore behind it."""
    return turned(list(outer) + list(reversed(inner)), mat, closed=True, detail=detail, **kw)


def block(centre, size, mat, bevel=0.0015, turn=None, detail=1.0):
    c, h = Vector(centre), Vector(size) / 2
    return tag(kit.box(c - h, c + h, MATS[mat], bevel=bevel, turn=turn), detail)


def slab(outline, place, depth, mat, bevel=0.0012, detail=1.0):
    return tag(kit.prism(outline, place, depth, MATS[mat], bevel=bevel), detail)


def wire(points, radius, mat, sides=10, per=8, detail=1.0):
    path = kit.curve([Vector(p) for p in points], per=per) if len(points) > 2 else [Vector(p) for p in points]
    return tag(kit.tube(path, radius, MATS[mat], sides=sides), detail)


def screw(at, axis, radius=0.0032, mat="steel", lift=0.0014):
    """A socket-head screw; `axis` is the way it faces, like "+x"."""
    sign = 1 if axis[0] == "+" else -1
    i = "xyz".index(axis[1])
    d = at[i]
    other = {"x": (at[1], at[2]), "y": (at[0], at[2]), "z": (at[0], at[1])}[axis[1]]
    e = [(d - sign * 0.002, radius), (d + sign * lift * 0.7, radius), (d + sign * lift, radius * 0.86),
         (d + sign * lift, radius * 0.5), (d + sign * lift * 0.1, radius * 0.45)]
    return turned(e, mat, at=other, axis=axis[1], sides=14, detail=1.3)


def knurled(at, axis, d0, d1, radius, mat, teeth=20, detail=1.3):
    """A drum with a gripped rim, for turrets and thumb nuts."""
    verts, faces, ring = [], [], teeth * 4
    rows = [(d0, 0.93), (d0 + (d1 - d0) * 0.1, 1), (d0 + (d1 - d0) * 0.82, 1), (d1, 0.88)]
    for d, k in rows:
        for i in range(ring):
            t = math.tau * i / ring
            r = radius * k * (1 if i % 4 in (0, 1) else 0.93)
            c, s = math.cos(t) * r, math.sin(t) * r
            verts.append({"x": (d, at[0] + c, at[1] + s), "y": (at[0] + s, d, at[1] + c),
                          "z": (at[0] + s, at[1] + c, d)}[axis])
    for i in range(len(rows) - 1):
        for k in range(ring):
            m = (k + 1) % ring
            faces.append((i * ring + k, i * ring + m, (i + 1) * ring + m, (i + 1) * ring + k))
    faces += [tuple(range(ring)), tuple((len(rows) - 1) * ring + k for k in range(ring))]
    return tag(kit.add("knurled", verts, faces, MATS[mat], 25), detail)


class Graph:
    """Short names for the shader nodes the finishes are mixed from."""

    def __init__(self, mat):
        self.tree = mat.node_tree
        self.tree.nodes.clear()

    def node(self, kind, inputs=(), out=0, **settings):
        n = self.tree.nodes.new(kind)
        for key, value in settings.items():
            setattr(n, key, value)
        for key, value in dict(inputs).items():
            self.put(n.inputs[key], value)
        return n.outputs[out]

    def put(self, socket, value):
        if isinstance(value, bpy.types.NodeSocket):
            self.tree.links.new(value, socket)
        else:
            socket.default_value = value

    def math(self, op, a, b=0.0, clamp=False):
        return self.node("ShaderNodeMath", {0: a, 1: b}, operation=op, use_clamp=clamp)

    def ramp(self, x, a, b):
        return self.node("ShaderNodeMapRange", {"Value": x, "From Min": a, "From Max": b}, clamp=True)

    def noise(self, scale, detail=4.0, stretch=None):
        at = self.node("ShaderNodeTexCoord", out="Object")
        if stretch:
            at = self.node("ShaderNodeMapping", {"Vector": at, "Scale": stretch})
        return self.node("ShaderNodeTexNoise", {"Vector": at, "Scale": scale, "Detail": detail}, out=0)

    def mix(self, t, a, b):
        return self.node("ShaderNodeMix", {0: t, 6: a, 7: b}, out=2, data_type="RGBA")

    def blend(self, t, a, b):
        return self.node("ShaderNodeMix", {0: t, 2: a, 3: b}, out=0, data_type="FLOAT")


def paint(name, wrap):
    """Builds one finish. Its three results are kept for `bake`."""
    rgb, metal, rough, wear, under, under_metal, grain, depth = FINISH[name]
    mat = MATS[name]
    mat.use_nodes = True
    g = Graph(mat)
    colour, bare = (*linear(rgb), 1), (*linear(under), 1)
    if name in CAMO:
        shades, scale = CAMO[name]
        colour = (*linear(shades[0]), 1)
        at = g.node("ShaderNodeTexCoord", out="Object")
        for n, shade in enumerate(shades[1:]):
            moved = g.node("ShaderNodeMapping", {"Vector": at, "Location": (0.31 * n, 0.17 * n, 0.53 * n), "Scale": (1, 1, 0.55)})
            blot = g.node("ShaderNodeTexNoise", {"Vector": moved, "Scale": scale, "Detail": 2.5, "Roughness": 0.45}, out=0)
            colour = g.mix(g.ramp(blot, 0.540 + 0.012 * n, 0.550 + 0.012 * n), colour, (*linear(shade), 1))
    # Edges: where a rounded normal leaves the true one.
    flat = g.node("ShaderNodeNewGeometry", out="Normal")
    soft = g.node("ShaderNodeBevel", {"Radius": 0.0016}, samples=8)
    dot = g.node("ShaderNodeVectorMath", {0: flat, 1: soft}, out="Value", operation="DOT_PRODUCT")
    edge = g.ramp(dot, 0.985, 0.80)
    patch = g.ramp(g.noise(55, 6), 0.40, 0.66)
    chips = g.math("MULTIPLY", edge, g.math("MULTIPLY", g.math("ADD", patch, 0.18), wear), True)
    # Rubs along the bore from slings, hands and racks.
    rubs = g.ramp(g.noise(230, 3, (1, 1, 0.045)), 0.665, 0.735)
    rubs = g.math("MULTIPLY", rubs, g.math("MULTIPLY", g.ramp(g.noise(16, 3), 0.50, 0.70), wear * 0.55))
    worn = g.math("MAXIMUM", chips, rubs)
    near = g.node("ShaderNodeAmbientOcclusion", {"Distance": 0.012}, out="AO", samples=8)
    wide = g.node("ShaderNodeAmbientOcclusion", {"Distance": 0.060}, out="AO", samples=8)
    dirt = g.math("MULTIPLY", g.ramp(near, 0.95, 0.35), g.ramp(g.noise(70, 5), 0.30, 0.62))
    dust = g.math("MULTIPLY", g.ramp(g.noise(22, 6), 0.46, 0.76), DUST[0])
    # Broad fading, then stencils, dust, dirt and bare edges over it.
    tone = g.node("ShaderNodeHueSaturation", {"Value": g.math("ADD", 0.80, g.math("MULTIPLY", g.noise(9, 5), 0.42)), "Color": colour})
    metalness, roughness = metal, g.math("ADD", rough - 0.09, g.math("MULTIPLY", g.noise(38, 6), 0.18))
    if wrap:
        at = g.node("ShaderNodeUVMap", uv_map="wrap")
        pic = g.tree.nodes.new("ShaderNodeTexImage")
        pic.image, pic.extension = wrap, "CLIP"
        g.put(pic.inputs[0], at)
        ink = g.math("MULTIPLY", pic.outputs[1], g.math("SUBTRACT", 1, g.math("MULTIPLY", g.ramp(g.noise(160, 5), 0.54, 0.68), 0.7)))
        tone = g.mix(ink, tone, pic.outputs[0])
    tone = g.mix(dust, tone, (*linear(0x8A7F66), 1))
    tone = g.mix(g.math("MULTIPLY", dirt, 0.75), tone, (*linear(0x1E1A14), 1))
    tone = g.mix(worn, tone, bare)
    metalness = g.blend(worn, metalness, under_metal)
    roughness = g.blend(worn, roughness, 0.34 if under_metal else 0.6)
    roughness = g.math("ADD", roughness, g.math("MULTIPLY", g.math("ADD", dust, dirt), 0.22), True)
    height = g.math("SUBTRACT", g.math("MULTIPLY", g.noise(grain, 3), depth), g.math("MULTIPLY", worn, 0.10))
    if name in ("paint", "case"):  # the wound fibre shows faintly through
        weave = g.node("ShaderNodeTexWave", {"Vector": g.node("ShaderNodeTexCoord", out="Object"), "Scale": 95.0, "Distortion": 1.2, "Detail": 2.0},
                       out=1, bands_direction="Z")
        height = g.math("ADD", height, g.math("MULTIPLY", weave, 0.10))
    normal = g.node("ShaderNodeBump", {"Strength": 0.55, "Distance": 0.0011, "Height": height, "Normal": soft})
    surface = g.node("ShaderNodeBsdfPrincipled", {"Base Color": tone, "Metallic": metalness, "Roughness": roughness, "Normal": normal})
    orm = g.node("ShaderNodeCombineColor", {0: g.blend(0.35, wide, near), 1: roughness, 2: metalness})
    mat["results"] = 1
    end = g.tree.nodes.new("ShaderNodeOutputMaterial")
    return {"mat": mat, "end": end, "lit": surface,
            "colour": g.node("ShaderNodeEmission", {"Color": tone}), "orm": g.node("ShaderNodeEmission", {"Color": orm})}


def show(finishes, which):
    for f in finishes:
        f["mat"].node_tree.links.new(f[which], f["end"].inputs[0])


# ---------------------------------------------------------------- unwrap, bake, write


def unwrap(obj):
    """Packs one square; parts seen from close by get more of it."""
    mesh = obj.data
    layer = mesh.uv_layers.new(name="atlas")
    mesh.uv_layers.active = layer
    layer.active_render = True
    bpy.context.view_layer.objects.active = obj
    obj.select_set(True)
    bpy.ops.object.mode_set(mode="EDIT")
    bpy.ops.mesh.select_all(action="SELECT")
    bpy.ops.uv.smart_project(angle_limit=math.radians(60), island_margin=0.0, correct_aspect=False, scale_to_bounds=False)
    bpy.ops.uv.select_all(action="SELECT")
    bpy.ops.uv.average_islands_scale()
    bpy.ops.object.mode_set(mode="OBJECT")
    detail = mesh.attributes["detail"].data
    for poly in mesh.polygons:
        k = detail[poly.index].value
        mid = poly.center
        if math.hypot(mid.x, mid.y) < 0.0455 and poly.normal.x * mid.x + poly.normal.y * mid.y < 0:
            k *= 0.35  # the inside of the bore
        for loop in poly.loop_indices:
            mesh.uv_layers["atlas"].data[loop].uv *= k
    bpy.ops.object.mode_set(mode="EDIT")
    bpy.ops.mesh.select_all(action="SELECT")
    bpy.ops.uv.select_all(action="SELECT")
    bpy.ops.uv.pack_islands(rotate=True, scale=True, margin_method="FRACTION", margin=0.0022)
    bpy.ops.object.mode_set(mode="OBJECT")


def gather(parts, name, wrap):
    for obj in parts:
        kit.shade(obj)
        if obj.get("wrap"):
            wrap.uv(obj)
        else:
            layer = obj.data.uv_layers.new(name="wrap")
            layer.data.foreach_set("uv", [-1.0] * (2 * len(obj.data.loops)))
        mark = obj.data.attributes.new("detail", "FLOAT", "FACE")
        mark.data.foreach_set("value", [obj.get("detail", 1.0)] * len(obj.data.polygons))
    bpy.ops.object.select_all(action="DESELECT")
    for obj in parts:
        obj.select_set(True)
    bpy.context.view_layer.objects.active = parts[0]
    bpy.ops.object.join()
    out = bpy.context.view_layer.objects.active
    out.name = name
    tri = bmesh.new()
    tri.from_mesh(out.data)
    bmesh.ops.triangulate(tri, faces=tri.faces)
    tri.to_mesh(out.data)
    tri.free()
    unwrap(out)
    return out


def bake(obj, finishes, size, samples, folder):
    scene = bpy.context.scene
    files = {}
    for kind in ("colour", "orm", "normal"):
        image = bpy.data.images.new(f"{obj.name}-{kind}", size, size, float_buffer=False)
        image.colorspace_settings.name = "sRGB" if kind == "colour" else "Non-Color"
        for slot in obj.data.materials:
            nodes = slot.node_tree.nodes
            target = nodes.get("target") or nodes.new("ShaderNodeTexImage")
            target.name, target.image = "target", image
            nodes.active = target
        show(finishes, "lit" if kind == "normal" else kind)
        scene.cycles.samples = samples
        obj.data.uv_layers.active = obj.data.uv_layers["atlas"]
        bpy.ops.object.bake(type="NORMAL" if kind == "normal" else "EMIT", margin=6)
        pixels = np.empty(size * size * 4, dtype=np.float32)
        image.pixels.foreach_get(pixels)
        rgb = (np.clip(pixels.reshape(size, size, 4)[::-1, :, :3], 0, 1) * 255 + 0.5).astype(np.uint8)
        path = Path(folder) / f"{obj.name}-{kind}.jpg"
        Image.fromarray(rgb).save(path, quality=91 if kind != "orm" else 86, subsampling=0, optimize=True)
        files[kind] = path.read_bytes()
    return files


class Glb:
    def __init__(self):
        self.bin = bytearray()
        self.doc = {"asset": {"version": "2.0", "generator": "First Contact weapon models"}, "scene": 0,
                    "scenes": [], "nodes": [], "meshes": [], "materials": [], "textures": [], "images": [],
                    "samplers": [{"magFilter": 9729, "minFilter": 9987}], "accessors": [], "bufferViews": []}

    def view(self, data, target=None):
        while len(self.bin) % 4:
            self.bin.append(0)
        entry = {"buffer": 0, "byteOffset": len(self.bin), "byteLength": len(data)}
        if target:
            entry["target"] = target
        self.doc["bufferViews"].append(entry)
        self.bin.extend(data)
        return len(self.doc["bufferViews"]) - 1

    def array(self, a, kind, comp=5126, target=34962, **extra):
        self.doc["accessors"].append({"bufferView": self.view(a.tobytes(), target), "componentType": comp, "count": len(a), "type": kind, **extra})
        return len(self.doc["accessors"]) - 1

    def texture(self, data):
        self.doc["images"].append({"bufferView": self.view(data), "mimeType": "image/jpeg"})
        self.doc["textures"].append({"sampler": 0, "source": len(self.doc["images"]) - 1})
        return len(self.doc["textures"]) - 1

    def mesh(self, positions, normals, uvs, tangents, triangles, material):
        p = positions.astype(np.float32)
        attributes = {"POSITION": self.array(p, "VEC3", min=p.min(0).tolist(), max=p.max(0).tolist()),
                      "NORMAL": self.array(normals.astype(np.float32), "VEC3")}
        if uvs is not None:
            attributes["TEXCOORD_0"] = self.array(uvs.astype(np.float32), "VEC2")
            attributes["TANGENT"] = self.array(tangents.astype(np.float32), "VEC4")
        index = self.array(triangles.reshape(-1, 1).astype(np.uint32), "SCALAR", 5125, 34963)
        return {"attributes": attributes, "indices": index, "material": material}

    def write(self, path):
        while len(self.bin) % 4:
            self.bin.append(0)
        self.doc["buffers"] = [{"byteLength": len(self.bin)}]
        text = json.dumps(self.doc, separators=(",", ":")).encode()
        text += b" " * (-len(text) % 4)
        with open(path, "wb") as f:
            f.write(struct.pack("<III", 0x46546C67, 2, 28 + len(text) + len(self.bin)))
            f.write(struct.pack("<II", len(text), 0x4E4F534A) + text)
            f.write(struct.pack("<II", len(self.bin), 0x004E4942) + self.bin)


def read_glb(path):
    """A model's description and its data."""
    raw = Path(path).read_bytes()
    size = struct.unpack("<I", raw[12:16])[0]
    return json.loads(raw[20:20 + size]), raw[28 + size:]


def accessor(doc, data, index):
    a = doc["accessors"][index]
    v = doc["bufferViews"][a["bufferView"]]
    kind = {5126: "<f4", 5125: "<u4", 5123: "<u2", 5121: "u1"}[a["componentType"]]
    wide = {"SCALAR": 1, "VEC2": 2, "VEC3": 3, "VEC4": 4}[a["type"]]
    start = v.get("byteOffset", 0) + a.get("byteOffset", 0)
    step = v.get("byteStride") or np.dtype(kind).itemsize * wide
    return np.stack([np.frombuffer(data, kind, wide, start + i * step) for i in range(a["count"])])


def pieces(spots, faces):
    """Splits a mesh into its loose pieces, as (vertices, triangles)."""
    verts, index = np.unique(spots.round(6), axis=0, return_inverse=True)
    tris = index.reshape(-1)[faces.astype(int)]
    root = np.arange(len(verts))
    while True:
        low = root[tris].min(1)
        new = root.copy()
        np.minimum.at(new, tris.reshape(-1), np.repeat(low, 3))
        new = new[new]
        if (new == root).all():
            break
        root = new
    for r in np.unique(root):
        mine = tris[root[tris[:, 0]] == r]
        mine = mine[(mine[:, 0] != mine[:, 1]) & (mine[:, 1] != mine[:, 2]) & (mine[:, 0] != mine[:, 2])]
        if len(mine):
            used, local = np.unique(mine, return_inverse=True)
            yield verts[used], local.reshape(-1, 3)


def corners(obj):
    mesh = obj.data
    mesh.calc_tangents(uvmap="atlas")
    n = len(mesh.loops)
    ids = np.empty(n, dtype=np.int64)
    mesh.loops.foreach_get("vertex_index", ids)
    spots = np.empty(len(mesh.vertices) * 3)
    mesh.vertices.foreach_get("co", spots)
    normals, tangents, signs, uvs = np.empty(n * 3), np.empty(n * 3), np.empty(n), np.empty(n * 2)
    mesh.loops.foreach_get("normal", normals)
    mesh.loops.foreach_get("tangent", tangents)
    mesh.loops.foreach_get("bitangent_sign", signs)
    mesh.uv_layers["atlas"].data.foreach_get("uv", uvs)
    uvs = uvs.reshape(-1, 2)
    uvs[:, 1] = 1 - uvs[:, 1]
    rows = np.hstack([spots.reshape(-1, 3)[ids], normals.reshape(-1, 3), uvs, tangents.reshape(-1, 3), signs[:, None]])
    _, first, index = np.unique(np.round(rows, 4), axis=0, return_index=True, return_inverse=True)
    rows = rows[first]
    index = index.reshape(-1, 3)
    p = rows[:, :3]
    area = np.linalg.norm(np.cross(p[index[:, 1]] - p[index[:, 0]], p[index[:, 2]] - p[index[:, 0]]), axis=1)
    slots = np.empty(len(mesh.polygons), dtype=np.int32)
    mesh.polygons.foreach_get("material_index", slots)
    coats = np.array([COAT.get(m.name, "") for m in mesh.materials])[slots]
    return rows, index[area > 1e-10], coats[area > 1e-10]


def lens(centre, radius, z, bulge, sides=32, rows=5):
    """A coated lens facing away from the sight's middle."""
    p, n, tri = [(centre.x, centre.y, z + bulge)], [(0, 0, math.copysign(1, bulge))], []
    for i in range(1, rows + 1):
        k = i / rows
        for j in range(sides):
            t = math.tau * j / sides
            p.append((centre.x + math.cos(t) * radius * k, centre.y + math.sin(t) * radius * k, z + bulge * (1 - k * k)))
            v = Vector((math.cos(t) * k * 0.45, math.sin(t) * k * 0.45, math.copysign(1, bulge))).normalized()
            n.append(tuple(v))
    ring = lambda i, j: 1 + (i - 1) * sides + j % sides  # noqa: E731
    for j in range(sides):
        tri.append((0, ring(1, j), ring(1, j + 1)))
        for i in range(1, rows):
            tri += [(ring(i, j), ring(i + 1, j), ring(i + 1, j + 1)), (ring(i, j), ring(i + 1, j + 1), ring(i, j + 1))]
    tri = np.array(tri)
    return np.array(p), np.array(n), tri if bulge > 0 else tri[:, ::-1]


# ---------------------------------------------------------------- render, export


def studio(out, view, size, samples, clear):
    """Renders the unbaked model from `view`: an eye, a target and a lens."""
    scene = bpy.context.scene
    turn = kit.TO_BLENDER.to_3x3()
    for obj in [o for o in scene.objects if o.type == "MESH"]:
        obj.matrix_world = kit.TO_BLENDER
    world = bpy.data.worlds.new("w")
    world.use_nodes = True
    world.node_tree.nodes["Background"].inputs[0].default_value = (0.62, 0.70, 0.80, 1)
    world.node_tree.nodes["Background"].inputs[1].default_value = 0.55
    scene.world = world
    for at, power, wide in (((-1.4, 1.5, 0.3), 60, 1.2), ((1.5, 1.2, -0.6), 45, 1.0), ((0.2, 0.9, -2.0), 40, 0.8), ((0.0, 1.9, -0.4), 30, 1.6)):
        lamp = bpy.data.lights.new("area", "AREA")
        lamp.energy, lamp.size = power, wide
        light = bpy.data.objects.new("area", lamp)
        light.location = turn @ Vector(at)
        light.rotation_euler = (turn @ (Vector(at) - Vector((0, -0.08, -0.45)))).to_track_quat("Z", "Y").to_euler()
        bpy.context.collection.objects.link(light)
    eye, look, lens = view
    cam = bpy.data.cameras.new("cam")
    cam.lens, cam.clip_start = lens, 0.005
    camera = bpy.data.objects.new("cam", cam)
    e, l = turn @ Vector(eye), turn @ Vector(look)
    camera.location = e
    camera.rotation_euler = (l - e).to_track_quat("-Z", "Y").to_euler()
    bpy.context.collection.objects.link(camera)
    scene.camera = camera
    scene.cycles.samples, scene.cycles.use_denoising = samples, True
    scene.cycles.transparent_max_bounces = 16
    scene.render.film_transparent = clear
    scene.view_settings.view_transform = "Standard"
    scene.render.resolution_x, scene.render.resolution_y = size
    scene.render.image_settings.color_mode = "RGBA"
    scene.render.filepath = str(out)
    bpy.ops.render.render(write_still=True)


def materials(glb, files, names):
    """Adds a material of each name. They share the baked textures."""
    orm, colour, normal = (glb.texture(files[k]) for k in ("orm", "colour", "normal"))
    for name in names:
        glb.doc["materials"].append({
            "name": name,
            "pbrMetallicRoughness": {"baseColorTexture": {"index": colour}, "metallicRoughnessTexture": {"index": orm}},
            "normalTexture": {"index": normal}, "occlusionTexture": {"index": orm}})


def export(name, parts, finishes, size, samples, shift=(0, 0, 0)):
    obj = gather(parts, name, None)
    print(name, len(obj.data.polygons), "triangles", flush=True)
    with tempfile.TemporaryDirectory() as folder:
        files = bake(obj, finishes, size, samples, folder)
    glb = Glb()
    rows, index, coats = corners(obj)
    rows[:, :3] -= np.array(shift)
    surfaces = []
    looks = np.unique(coats)
    materials(glb, files, [coat or name for coat in looks])
    for look, coat in enumerate(looks):
        used, local = np.unique(index[coats == coat], return_inverse=True)
        r = rows[used]
        surfaces.append(glb.mesh(r[:, :3], r[:, 3:6], r[:, 6:8], r[:, 8:12], local.reshape(-1, 3), look))
    glb.doc["meshes"].append({"name": name, "primitives": surfaces})
    glb.doc["nodes"].append({"name": name, "mesh": 0})
    glb.doc["scenes"].append({"name": name, "nodes": [0]})
    out = KIT / f"{name}.glb"
    glb.write(out)
    print(out.name, out.stat().st_size // 1024, "KB", flush=True)
    bpy.data.objects.remove(obj)


def run(about, models, views):
    """Writes each (name, maker, texture size, origin), or renders them all."""
    ask = argparse.ArgumentParser(description=about, formatter_class=argparse.RawDescriptionHelpFormatter)
    ask.add_argument("--preview", help="only render the unbaked model into this folder")
    ask.add_argument("--view", default="left")
    ask.add_argument("--threads", type=int, default=0)
    ask.add_argument("--size", default="1100x620")
    ask.add_argument("--samples", type=int, default=16)
    args = ask.parse_args()
    kit.reset()
    scene = bpy.context.scene
    scene.render.engine = "CYCLES"
    if args.threads:
        scene.render.threads_mode, scene.render.threads = "FIXED", args.threads
    for key in FINISH:
        MATS[key] = bpy.data.materials.new(key)
    finishes = [paint(key, None) for key in FINISH]
    if not args.preview:
        for name, make, size, origin in models:
            export(name, make(), finishes, size, 10, origin)
        return
    parts = [part for _, make, _, _ in models for part in make()]
    show(finishes, "lit")
    for obj in parts:
        kit.shade(obj)
    print("triangles", sum(len(p.vertices) - 2 for o in parts for p in o.data.polygons), flush=True)
    view = ((0, 0, -0.02), (0, 0, -1), 22) if args.view == "aim" else views[args.view]
    Path(args.preview).mkdir(parents=True, exist_ok=True)
    studio(Path(args.preview) / f"{args.view}.png", view, tuple(map(int, args.size.split("x"))), args.samples, True)
