#!/usr/bin/env python3
"""Park cars along the streets west of the Embassy: assets/embassy-avenue-cars.glb.

    python3 scripts/make-avenue-cars.py   (bpy and numpy; from the repository root)

Nobody comes closer than about 10 m, so these are light copies of the Main
Street saloon and the escort's SUV: whole models thinned as one skin, without
what the glass hides. Copies share their meshes, so the game batches them;
only the painted shell differs by colour. In map coordinates, for a model at
the origin.
"""

import importlib.util
import math
import tempfile
from pathlib import Path

import bpy
import numpy as np

HERE = Path(__file__).resolve().parent
spec = importlib.util.spec_from_file_location("street", HERE / "make-street-cars.py")
street = importlib.util.module_from_spec(spec)
spec.loader.exec_module(street)

HIDDEN = ("Suspension", "Seat", "Dash", "Cabin", "Grey leather", "Flag", "Gold fringe", "Crest", "Brake", "Red calliper", "Plate lettering", "Taxi")
FLOOR = -0.03
# Source, the name of its paint, and about how many triangles to keep.
MODELS = {"saloon": ("embassy-sedan.glb", "Lacquered", 9000), "suv": ("embassy-escort-suv.glb", "Black clearcoat", 11000)}
PAINTS = {"green": (0.24, 0.33, 0.29), "white": (0.82, 0.82, 0.79), "red": (0.45, 0.09, 0.08), "silver": (0.56, 0.58, 0.60), "blue": (0.12, 0.21, 0.36), "black": (0.05, 0.055, 0.06), "sand": (0.62, 0.55, 0.42)}
SOUTH, NORTH, EAST, WEST = 0, 180, 90, -90  # where the nose points
# x, z, nose, model, paint
CARS = [
    (-69.95, -36.2, SOUTH, "saloon", "blue"), (-69.95, -29.8, SOUTH, "suv", "black"), (-69.95, -17.0, SOUTH, "saloon", "white"), (-69.95, 16.4, SOUTH, "saloon", "red"),
    (-69.95, 24.2, SOUTH, "suv", "silver"), (-69.95, 36.3, SOUTH, "saloon", "green"), (-57.95, 17.2, NORTH, "saloon", "silver"), (-57.95, -16.5, NORTH, "suv", "white"),
    (-80.6, -5.4, WEST, "saloon", "red"), (-90.2, -5.4, WEST, "suv", "blue"), (-83.2, 6.4, EAST, "saloon", "black"), (-94.0, 6.4, EAST, "saloon", "sand"),
    (-97.0, -5.4, WEST, "saloon", "silver"), (-108.6, -5.4, WEST, "saloon", "green"), (-114.9, -5.4, WEST, "suv", "black"), (-126.0, -5.4, WEST, "saloon", "white"), (-137.0, -5.4, WEST, "saloon", "blue"),
    (-100.4, 6.4, EAST, "suv", "white"), (-111.5, 6.4, EAST, "saloon", "red"), (-124.2, 6.4, EAST, "saloon", "silver"), (-131.0, 6.4, EAST, "suv", "blue"),
    (-69.95, -66.0, SOUTH, "saloon", "sand"), (-69.95, -73.2, SOUTH, "saloon", "white"), (-69.95, -86.0, SOUTH, "suv", "blue"), (-69.95, 66.8, SOUTH, "saloon", "black"), (-69.95, 78.0, SOUTH, "suv", "red"), (-69.95, 85.0, SOUTH, "saloon", "silver"),
    (-57.95, -40.0, NORTH, "saloon", "red"), (-57.95, 38.0, NORTH, "saloon", "blue"),
]


def thin(source, count, path):
    """The whole car as one skin of about `count` triangles, on its wheels at y 0."""
    bpy.ops.wm.read_factory_settings(use_empty=True)
    bpy.ops.import_scene.gltf(filepath=f"assets/{source}")
    objs = [o for o in bpy.context.scene.objects if o.type == "MESH"]
    bpy.ops.object.select_all(action="DESELECT")
    for o in objs:
        o.data = o.data.copy()
        if o.data.has_custom_normals:
            with bpy.context.temp_override(object=o, active_object=o):
                bpy.ops.mesh.customdata_custom_splitnormals_clear()
        o.select_set(True)
    bpy.context.view_layer.objects.active = objs[0]
    bpy.ops.object.parent_clear(type="CLEAR_KEEP_TRANSFORM")
    bpy.ops.object.transform_apply(location=True, rotation=True, scale=True)
    bpy.ops.object.join()
    obj = bpy.context.view_layer.objects.active
    slots = {i for i, m in enumerate(obj.data.materials) if m.name.startswith(HIDDEN)}
    bpy.ops.object.mode_set(mode="EDIT")
    bpy.ops.mesh.select_all(action="DESELECT")
    bpy.ops.object.mode_set(mode="OBJECT")
    for f in obj.data.polygons:
        f.select = f.material_index in slots
    bpy.ops.object.mode_set(mode="EDIT")
    bpy.ops.mesh.delete(type="FACE")
    bpy.ops.mesh.select_all(action="SELECT")
    bpy.ops.mesh.remove_doubles(threshold=0.0015)
    bpy.ops.object.mode_set(mode="OBJECT")
    mod = obj.modifiers.new("thin", "DECIMATE")
    mod.ratio = count / sum(len(f.vertices) - 2 for f in obj.data.polygons)
    bpy.ops.object.modifier_apply(modifier="thin")
    bpy.ops.object.shade_smooth_by_angle(angle=math.radians(34))
    low = min((obj.matrix_world @ v.co).z for v in obj.data.vertices)
    obj.data.transform(__import__("mathutils").Matrix.Translation((0, 0, -low)))
    for o in list(bpy.context.scene.objects):
        if o is not obj:
            bpy.data.objects.remove(o)
    bpy.ops.export_scene.gltf(filepath=str(path), export_format="GLB", export_yup=True, export_vertex_color="ACTIVE", export_all_vertex_colors=False)


def main():
    out = street.Glb(HERE.parent / "assets" / "embassy-sedan.glb")  # only for its writer
    doc = {"asset": {"version": "2.0", "generator": "First Contact scripts/make-avenue-cars.py"}, "scene": 0, "scenes": [{"nodes": []}],
           "nodes": [], "meshes": [], "materials": [], "accessors": [], "bufferViews": [], "buffers": [{"byteLength": 0}]}
    out.doc = doc
    out.bin = bytearray()
    total, bodies = 0, {}
    with tempfile.TemporaryDirectory() as folder:
        for kind, cars in (("light", CARS),):
            for model, (source, paint, count) in MODELS.items():
                path = Path(folder) / f"{model}-{kind}.glb"
                thin(source, count, path)
                glb = street.Glb(path)
                prims, shell = [], None
                for prim in next(m for m in glb.doc["meshes"])["primitives"]:
                    material = glb.doc["materials"][prim["material"]]
                    names = [m["name"] for m in doc["materials"]]
                    if material["name"] not in names:
                        doc["materials"].append(material)
                        names.append(material["name"])
                    read = {k: glb.view(v) for k, v in prim["attributes"].items() if k in ("POSITION", "NORMAL", "COLOR_0")}
                    index = glb.view(prim["indices"]).astype(np.uint32)
                    colour = read["COLOR_0"].astype(np.float64)
                    colour /= 65535 if colour.max() > 255 else 255 if colour.max() > 1 else 1
                    if colour.shape[1] == 3:
                        colour = np.concatenate([colour, np.ones((len(colour), 1))], 1)
                    put = lambda c: out.append((np.clip(c, 0, 1) * 65535).astype(np.uint16), street.ARRAY, "VEC4", True)  # noqa: E731
                    new = {"material": names.index(material["name"]), "attributes": {"POSITION": out.append(read["POSITION"].astype(np.float32), street.ARRAY, "VEC3"), "NORMAL": out.append(read["NORMAL"].astype(np.float32), street.ARRAY, "VEC3")},
                           "indices": out.append(index.reshape(-1, 1), 34963, "SCALAR")}
                    if material["name"].startswith(paint):
                        shell = new, colour, len(index) // 3
                    else:
                        new["attributes"]["COLOR_0"] = put(colour)
                        prims.append((new, len(index) // 3))
                doc["meshes"].append({"name": f"{model} {kind}", "primitives": [q for q, _ in prims]})
                body = len(doc["meshes"]) - 1
                light = shell[1][:, :3].max(1, keepdims=True)
                light = np.clip(light / np.percentile(light, 90), 0, 1.05)
                shells = {}
                for name in sorted({c[4] for c in cars if c[3] == model}):
                    rgb = np.concatenate([street.srgb_to_linear(PAINTS[name]) * light, np.ones((len(light), 1))], 1)
                    doc["meshes"].append({"name": f"{model} {kind} {name}", "primitives": [{**shell[0], "attributes": {**shell[0]["attributes"], "COLOR_0": put(rgb)}}]})
                    shells[name] = len(doc["meshes"]) - 1
                bodies[model, kind] = body, shells, sum(n for _, n in prims) + shell[2]
            for x, z, nose, model, name in cars:
                body, shells, count = bodies[model, kind]
                total += count
                turn = math.radians(nose) / 2
                first = len(doc["nodes"])
                doc["nodes"] += [{"name": "body", "mesh": body}, {"name": "shell", "mesh": shells[name]},
                                 {"name": f"Parked {name} {model}", "translation": [x, FLOOR, z], "rotation": [0, math.sin(turn), 0, math.cos(turn)], "children": [first, first + 1]}]
                doc["scenes"][0]["nodes"].append(first + 2)
    path = HERE.parent / "assets" / "embassy-avenue-cars.glb"
    out.save(path)
    print(path.name, path.stat().st_size, "bytes;", {k: v[2] for k, v in bodies.items()}, "triangles;", len(CARS), "cars,", total, "in all")


if __name__ == "__main__":
    main()
