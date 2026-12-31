#!/usr/bin/env python3
"""Fill the parking garage's ground floor: assets/embassy-parked-cars.glb.

    python3 scripts/make-parked-cars.py   (bpy and numpy; from the repository root)

Lightens the Main Street saloon (assets/embassy-sedan.glb) for a car that
nobody gets into: its chassis, seats and trim are thinned out where the bodywork
hides them, while the bodywork stays whole. Every car in embassy_garage.CARS
then shares those meshes; only the painted shell differs by colour, so the game
batches the rest. In map coordinates, for a model at the origin.
"""

import importlib.util
import math
import sys
import tempfile
from pathlib import Path

import bpy
import numpy as np

HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE))
import embassy_garage  # noqa: E402

spec = importlib.util.spec_from_file_location("street", HERE / "make-street-cars.py")
street = importlib.util.module_from_spec(spec)
spec.loader.exec_module(street)

# The share of its triangles each finish keeps.
KEEP = {"Suspension": 0.12, "Satin": 0.42, "Brushed": 0.45, "Seat": 0.12, "Dash": 0.3, "Road rubber": 0.4, "Halogen": 0.5, "Ruby": 0.4, "Amber": 0.4, "Lacquered": 0.8}
PAINTS = {"green": (0.30, 0.37, 0.34), "white": (0.86, 0.85, 0.81), "red": (0.47, 0.10, 0.09), "silver": (0.58, 0.60, 0.61), "blue": (0.13, 0.22, 0.36)}


def thin(path):
    bpy.ops.wm.read_factory_settings(use_empty=True)
    bpy.ops.import_scene.gltf(filepath="assets/embassy-sedan.glb")
    for mesh in {o.data for o in bpy.context.scene.objects if o.type == "MESH"}:
        users = [o for o in bpy.context.scene.objects if o.data is mesh]
        obj = users[0]
        bpy.ops.object.select_all(action="DESELECT")
        obj.data = mesh.copy()
        obj.select_set(True)
        bpy.context.view_layer.objects.active = obj
        bpy.ops.object.mode_set(mode="EDIT")
        bpy.ops.mesh.select_all(action="SELECT")
        bpy.ops.mesh.separate(type="MATERIAL")
        bpy.ops.object.mode_set(mode="OBJECT")
        parts = list(bpy.context.selected_objects)
        for part in parts:
            bpy.context.view_layer.objects.active = part
            name = part.data.materials[part.data.polygons[0].material_index].name
            if part.data.has_custom_normals:
                bpy.ops.mesh.customdata_custom_splitnormals_clear()
            bpy.ops.object.mode_set(mode="EDIT")
            bpy.ops.mesh.select_all(action="SELECT")
            bpy.ops.mesh.remove_doubles(threshold=0.0002)
            bpy.ops.object.mode_set(mode="OBJECT")
            keep = next((v for k, v in KEEP.items() if name.startswith(k)), 1.0)
            if keep < 1 and len(part.data.polygons) > 200:
                mod = part.modifiers.new("thin", "DECIMATE")
                mod.ratio = keep
                bpy.ops.object.modifier_apply(modifier="thin")
        bpy.ops.object.select_all(action="DESELECT")
        for part in parts:
            part.select_set(True)
        bpy.context.view_layer.objects.active = obj
        bpy.ops.object.join()
        bpy.ops.object.shade_smooth_by_angle(angle=math.radians(32))
        for user in users[1:]:
            user.data = obj.data
    bpy.ops.export_scene.gltf(filepath=str(path), export_format="GLB", export_yup=True, export_vertex_color="ACTIVE", export_all_vertex_colors=False)


def main():
    with tempfile.TemporaryDirectory() as folder:
        path = Path(folder) / "car.glb"
        thin(path)
        glb = street.Glb(path)
    doc = glb.doc
    paint = next(i for i, m in enumerate(doc["materials"]) if m["name"].startswith("Lacquered"))
    source = doc["nodes"]
    body = next(n for n in source if n.get("mesh") is not None and any(p["material"] == paint for p in doc["meshes"][n["mesh"]]["primitives"]))
    mesh = doc["meshes"][body["mesh"]]
    shell = next(p for p in mesh["primitives"] if p["material"] == paint)
    mesh["primitives"].remove(shell)
    shade = glb.view(shell["attributes"]["COLOR_0"])[:, :3].astype(np.float64)
    shade /= 65535 if shade.max() > 255 else (255 if shade.max() > 1 else 1)
    light = shade.max(1, keepdims=True)
    light /= np.percentile(light, 90)
    meshes = {}
    for name in sorted({c[3] for c in embassy_garage.CARS}):
        rgb = np.clip(street.srgb_to_linear(PAINTS[name]) * light, 0, 1)
        colour = np.concatenate([rgb, np.ones((len(rgb), 1))], 1)
        prim = {**shell, "attributes": {**shell["attributes"], "COLOR_0": glb.append((colour * 65535).astype(np.uint16), street.ARRAY, "VEC4", True)}}
        doc["meshes"].append({"name": f"Shell {name}", "primitives": [prim]})
        meshes[name] = len(doc["meshes"]) - 1
    parts = [n for n in source if n.get("mesh") is not None]
    nodes, roots = [], []
    for x, z, nose, name in embassy_garage.CARS:
        children = []
        for n in parts:
            children.append(len(nodes))
            nodes.append({k: v for k, v in n.items() if k not in ("children",)})
        children.append(len(nodes))
        nodes.append({**{k: v for k, v in body.items() if k != "children"}, "name": f"Shell {name}", "mesh": meshes[name]})
        roots.append(len(nodes))
        # The saloon's nose points along +z.
        nodes.append({"name": f"Parked {name} saloon", "translation": [x, embassy_garage.FLOOR + 0.77, z], "rotation": [0, 0, 0, 1] if nose > 0 else [0, 1, 0, 0], "children": children})
    doc["nodes"], doc["scenes"], doc["scene"] = nodes, [{"nodes": roots}], 0
    doc["asset"]["generator"] = "First Contact scripts/make-parked-cars.py"
    out = HERE.parent / "assets" / "embassy-parked-cars.glb"
    out.unlink(missing_ok=True)
    glb.save(out)
    one = lambda i: sum(doc["accessors"][p["indices"]]["count"] // 3 for p in doc["meshes"][i]["primitives"])  # noqa: E731
    print(out.name, out.stat().st_size, "bytes;", sum(one(n["mesh"]) for n in parts) + one(meshes[name]), "triangles a car;", len(roots), "cars")


if __name__ == "__main__":
    main()
