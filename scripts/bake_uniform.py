"""Rebuild the field kit with uv run --python 3.11 --with bpy==4.3.0 --with 'numpy<2' scripts/bake_uniform.py.

The Blender source is parametric. The low meshes carry two bone weights
across each bend. The renderer supplies the actual game joints.
"""

from pathlib import Path
from math import cos, sin, pi, exp
import bpy
import numpy as np

OUT = Path(__file__).resolve().parents[1] / "assets" / "kit"


def save(name, rgb):
    image = bpy.data.images.new(name, width=len(rgb), height=len(rgb), alpha=False)
    image.colorspace_settings.name = "Non-Color"
    rgba = np.ones((*rgb.shape[:2], 4), dtype=np.float32)
    rgba[:, :, :3] = np.clip(rgb, 0, 1)
    image.pixels.foreach_set(rgba.ravel())
    image.filepath_raw = str(OUT / (name + ".png"))
    image.file_format = "PNG"
    image.save()


def bake(kind):
    # Orthographic projection of a periodic relief mesh onto one UV tile.
    # Average four source samples per texel before normalising the tangent normal.
    size = 512
    y, x = np.indices((size, size)) * (2 * pi / size)
    rng = np.random.default_rng(70)
    noise = rng.normal(size=x.shape)
    if kind == "twill":
        height = 0.14 * np.sin(48 * x) * np.sin(48 * y) + 0.065 * np.sin(
            84 * x + 54 * y
        )
        height += 0.09 * (np.cos(8 * x) ** 24 + np.cos(8 * y) ** 24) + 0.023 * noise
    else:
        height = 0.024 * noise + 0.042 * np.sin(88 * y + 0.4 * np.sin(x * 5))
        height -= 0.1 * (np.cos(x + 3 * y) ** 800)
    surface = bpy.data.meshes.new(kind)
    surface.from_pydata(
        np.stack((x * size / (2 * pi), y * size / (2 * pi), height), -1)
        .reshape(-1, 3)
        .tolist(),
        [],
        [
            (i, i + 1, i + size + 1, i + size)
            for i in range(size * (size - 1))
            if (i + 1) % size
        ],
    )
    normals = np.empty((size * size, 3), dtype=np.float32)
    surface.vertices.foreach_get("normal", normals.ravel())

    def reduce(a):
        return a.reshape(256, 2, 256, 2, -1).mean((1, 3))

    normal = reduce(normals)
    normal /= np.maximum(np.linalg.norm(normal, axis=-1, keepdims=True), 1e-6)
    save(kind + "-normal", normal * 0.5 + 0.5)
    # Approximate cavity visibility at three radii from the same relief.
    cavity = (
        sum(
            np.maximum(0, np.roll(height, d, axis) - height)
            for d in (-8, -3, -1, 1, 3, 8)
            for axis in (0, 1)
        )
        / 12
    )
    save(
        kind + "-orm",
        reduce(
            np.stack(
                (
                    1 - 1.6 * cavity,
                    0.91 - height * 0.65 + 0.045 * noise,
                    np.ones_like(x),
                ),
                -1,
            )
        ),
    )
    bpy.data.meshes.remove(surface)


def garment(name, leg, far):
    bpy.ops.wm.read_factory_settings(use_empty=True)
    # Local Blender Z becomes game Y. Origin is the knee or elbow.
    sides, rows = (8, 10) if far else (20, 36)
    length = 0.4 if leg else 0.34
    sign = -1 if leg else 1
    end = 0.68 if leg else 0.96
    vertices, faces, coords, weights = [], [], [], []
    for row in range(rows + 1):
        start = -1 if leg else -1.14
        t = start + (end - start) * row / rows
        radius = np.interp(
            t,
            [-1, -0.82, -0.35, 0, 0.32, 0.72, 0.96],
            [0.083, 0.101, 0.083, 0.073, 0.076, 0.059, 0.055]
            if leg
            else [0.052, 0.081, 0.071, 0.061, 0.067, 0.048, 0.041],
        )
        if not leg:
            if t < -1:
                radius = np.interp(t, [-1.14, -1.08, -1], [0.002, 0.045, 0.052])
            radius += 0.005 * exp(-(((t + 0.66) / 0.034) ** 2))
        for col in range(sides + 1):
            a = col * 2 * pi / sides
            wrinkle = (
                0.005 * sin(35 * t + 2 * sin(2 * a) + a) * exp(-9 * t * t)
                if not far
                else 0
            )
            r = radius + wrinkle + 0.002 * cos(3 * a + 5 * t)
            vertices.append((r * cos(a), r * sin(a), sign * t * length))
            coords.append((a / pi, t * length * 3))
            weights.append(min(1, max(0, 0.5 + t * 2.9)))
            if row and col:
                i = len(vertices) - 1
                face = [i - sides - 2, i - sides - 1, i, i - 1]
                faces.append(face[::-1] if leg else face)
    mesh = bpy.data.meshes.new(name)
    mesh.from_pydata(vertices, [], faces)
    uv = mesh.uv_layers.new()
    for poly in mesh.polygons:
        poly.use_smooth = True
        for loop in poly.loop_indices:
            uv.data[loop].uv = coords[mesh.loops[loop].vertex_index]
    obj = bpy.data.objects.new(name, mesh)
    bpy.context.collection.objects.link(obj)
    bpy.ops.object.armature_add(enter_editmode=True)
    rig = bpy.context.object
    upper = rig.data.edit_bones[0]
    upper.name = "proximal"
    upper.head, upper.tail = (0, 0, -sign * length), (0, 0, 0)
    lower = rig.data.edit_bones.new("distal")
    lower.head, lower.tail = (0, 0, 0), (0, 0, sign * length)
    lower.parent = upper
    bpy.ops.object.mode_set(mode="OBJECT")
    obj.modifiers.new("Skin", "ARMATURE").object = rig
    obj.parent = rig
    for bone in ("proximal", "distal"):
        group = obj.vertex_groups.new(name=bone)
        for i, w in enumerate(weights):
            group.add([i], w if bone == "distal" else 1 - w, "REPLACE")
    bpy.ops.export_scene.gltf(
        filepath=str(OUT / (name + ".glb")),
        export_format="GLB",
        export_animations=False,
        export_tangents=True,
        export_yup=True,
    )


if __name__ == "__main__":
    for kind in ("twill", "brushed"):
        bake(kind)
    for leg in (False, True):
        for far in (False, True):
            garment(
                ("trouser" if leg else "jacket") + ("-far" if far else "-near"),
                leg,
                far,
            )
