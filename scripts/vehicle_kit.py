"""Modelling helpers for make-embassy-vehicles.py, on Blender's bpy module.

Everything is written in the game's axes: x to the vehicle's left, y up and
z forward, in metres, with the ground at y 0.
"""

import math
import random

import bpy  # first: it brings bmesh and mathutils
import bmesh
from mathutils import Matrix, Vector
from mathutils.bvhtree import BVHTree

TO_BLENDER = Matrix(((1, 0, 0, 0), (0, 0, -1, 0), (0, 1, 0, 0), (0, 0, 0, 1)))


def reset():
    bpy.ops.wm.read_factory_settings(use_empty=True)


def material(name, rgb, metal, rough, alpha=1.0, glow=None):
    """`rgb` is an sRGB hex colour."""
    linear = [((c / 255 + 0.055) / 1.055) ** 2.4 if c > 10 else c / 255 / 12.92
              for c in ((rgb >> 16) & 255, (rgb >> 8) & 255, rgb & 255)]
    mat = bpy.data.materials.new(name)
    mat.use_nodes = True
    node = mat.node_tree.nodes["Principled BSDF"]
    node.inputs["Base Color"].default_value = (*linear, 1)
    node.inputs["Metallic"].default_value = metal
    node.inputs["Roughness"].default_value = rough
    node.inputs["Alpha"].default_value = alpha
    if glow:
        node.inputs["Emission Color"].default_value = (*glow, 1)
        node.inputs["Emission Strength"].default_value = 1
    mat["linear"] = linear
    mat["alpha"] = alpha
    mat["glow"] = glow or (0, 0, 0)
    mat["metal"], mat["rough"] = metal, rough
    return mat


def add(name, verts, faces, mat, smooth=35):
    """A mesh from game-space points. Edges sharper than `smooth` stay crisp."""
    mesh = bpy.data.meshes.new(name)
    mesh.from_pydata([tuple(v) for v in verts], [], faces)
    mesh.validate()
    obj = bpy.data.objects.new(name, mesh)
    bpy.context.collection.objects.link(obj)
    if mat:
        mesh.materials.append(mat)
    obj["smooth"] = smooth
    clean(obj)
    return obj


def clean(obj):
    bm = bmesh.new()
    bm.from_mesh(obj.data)
    bmesh.ops.remove_doubles(bm, verts=bm.verts, dist=1e-5)
    bmesh.ops.dissolve_degenerate(bm, edges=bm.edges, dist=1e-6)
    bmesh.ops.recalc_face_normals(bm, faces=bm.faces)
    bm.to_mesh(obj.data)
    bm.free()


def box(lo, hi, mat, bevel=0.006, steps=2, turn=None, name="box"):
    """An upright box between two corners, optionally turned about its centre."""
    lo, hi = Vector(lo), Vector(hi)
    centre, half = (lo + hi) / 2, (hi - lo) / 2
    bm = bmesh.new()
    bmesh.ops.create_cube(bm, size=2)
    for v in bm.verts:
        v.co = Vector((v.co.x * abs(half.x), v.co.y * abs(half.y), v.co.z * abs(half.z)))
    bevel = min(bevel, 0.45 * min(abs(h) * 2 for h in half))
    if bevel <= 0.004:
        steps = 1
    if bevel > 0:
        bmesh.ops.bevel(bm, geom=bm.edges[:], offset=bevel, segments=steps, profile=0.5,
                        affect="EDGES")
    pose = Matrix.Translation(centre) @ (turn.to_4x4() if turn else Matrix())
    bm.transform(pose)
    return finish(bm, name, mat)


def finish(bm, name, mat, smooth=35):
    mesh = bpy.data.meshes.new(name)
    bmesh.ops.recalc_face_normals(bm, faces=bm.faces)
    bm.to_mesh(mesh)
    bm.free()
    obj = bpy.data.objects.new(name, mesh)
    bpy.context.collection.objects.link(obj)
    if mat:
        mesh.materials.append(mat)
    obj["smooth"] = smooth
    return obj


def beam(a, b, width, height, mat, end=None, bevel=0.008, up=(0, 1, 0)):
    """A box section from `a` to `b`; `end` gives its (width, height) at b."""
    a, b = Vector(a), Vector(b)
    axis = (b - a).normalized()
    side = axis.cross(Vector(up)).normalized()
    top = side.cross(axis)
    w2, h2 = end or (width, height)
    bm = bmesh.new()
    rings = []
    for p, w, h in ((a, width, height), (b, w2, h2)):
        rings.append([bm.verts.new(p + side * (sx * w / 2) + top * (sy * h / 2))
                      for sx, sy in ((-1, -1), (1, -1), (1, 1), (-1, 1))])
    for i in range(4):
        j = (i + 1) % 4
        bm.faces.new((rings[0][i], rings[0][j], rings[1][j], rings[1][i]))
    bm.faces.new(rings[0][::-1])
    bm.faces.new(rings[1])
    if bevel:
        bmesh.ops.bevel(bm, geom=bm.edges[:], offset=bevel, segments=1 if bevel < 0.009 else 2, profile=0.5,
                        affect="EDGES")
    return finish(bm, "beam", mat)


def curve(points, per=8, closed=False):
    """A Catmull-Rom curve through the points."""
    p = [Vector(q) for q in points]
    n = len(p)
    out = []
    for i in range(n if closed else n - 1):
        if closed:
            a, b, c, d = p[i - 1], p[i], p[(i + 1) % n], p[(i + 2) % n]
        else:
            b, c = p[i], p[i + 1]
            a = p[i - 1] if i else b * 2 - c
            d = p[i + 2] if i + 2 < n else c * 2 - b
        for k in range(per):
            t = k / per
            out.append(0.5 * (2 * b + (c - a) * t + (2 * a - 5 * b + 4 * c - d) * t * t
                              + (3 * b - a - 3 * c + d) * t ** 3))
    if not closed:
        out.append(p[-1])
    return out


def fewer(radius, sides):
    """Small round parts need fewer sides to look round."""
    return min(sides, max(5, 2 * math.ceil(3 + 45 * radius)))


def thin(path, closed, slack):
    """Drops points that lie within `slack` of the line between their neighbours."""
    def keep(a, b):
        if b - a < 2:
            return []
        line = path[b % len(path)] - path[a]
        size = line.length_squared
        far, at = 0.0, a
        for i in range(a + 1, b):
            q = path[i] - path[a]
            gap = (q - line * (q.dot(line) / size if size > 1e-12 else 0)).length
            if gap > far:
                far, at = gap, i
        return keep(a, at) + [at] + keep(at, b) if far > slack else []

    n = len(path)
    if closed:
        half = n // 2
        return [path[i] for i in [0] + keep(0, half) + [half] + keep(half, n)]
    return [path[i] for i in [0] + keep(0, n - 1) + [n - 1]]


def tube(path, radius, mat, sides=10, closed=False, caps=True, flat=1.0):
    """A round bar along a path. `radius` may be a list, one per point."""
    p = [Vector(q) for q in path]
    if not isinstance(radius, (list, tuple)):
        sides = fewer(radius, sides)
        if len(p) > 3:
            p = thin(p, closed, min(0.0012, radius * 0.15))
    n = len(p)
    verts, faces = [], []
    normal = None
    for i, q in enumerate(p):
        before = p[i - 1] if i or closed else q
        after = p[(i + 1) % n] if i + 1 < n or closed else q
        axis = (after - before).normalized()
        if normal is None:
            pick = Vector((0, 1, 0)) if abs(axis.y) < 0.9 else Vector((1, 0, 0))
            normal = axis.cross(pick).normalized()
        else:
            normal = (normal - axis * normal.dot(axis)).normalized()
        other = axis.cross(normal)
        r = radius[i] if isinstance(radius, (list, tuple)) else radius
        for k in range(sides):
            t = math.tau * k / sides
            verts.append(q + normal * (math.cos(t) * r) + other * (math.sin(t) * r * flat))
    for i in range(n if closed else n - 1):
        j = (i + 1) % n
        for k in range(sides):
            m = (k + 1) % sides
            faces.append((i * sides + k, i * sides + m, j * sides + m, j * sides + k))
    if caps and not closed:
        faces.append(tuple(range(sides))[::-1])
        faces.append(tuple((n - 1) * sides + k for k in range(sides)))
    return add("tube", verts, faces, mat, 50)


def rod(a, b, radius, mat, sides=14, end=None):
    return tube([a, b], [radius, end if end is not None else radius], mat, sides)


def lathe(profile, centre, axis, mat, sides=40, smooth=35, closed=False):
    """Turns (radius, distance along axis) points about an axis."""
    sides = min(sides, max(8, 2 * math.ceil(6 + 60 * max(r for r, _ in profile)))) if sides > 8 else sides
    axis = Vector(axis).normalized()
    pick = Vector((0, 1, 0)) if abs(axis.y) < 0.9 else Vector((0, 0, 1))
    u = axis.cross(pick).normalized()
    v = axis.cross(u)
    centre = Vector(centre)
    verts, faces = [], []
    for r, d in profile:
        for k in range(sides):
            t = math.tau * k / sides
            verts.append(centre + axis * d + (u * math.cos(t) + v * math.sin(t)) * r)
    m = len(profile)
    for i in range(m if closed else m - 1):
        j = (i + 1) % m
        for k in range(sides):
            n = (k + 1) % sides
            faces.append((i * sides + k, i * sides + n, j * sides + n, j * sides + k))
    if not closed:
        for i in (0, m - 1):
            if profile[i][0] > 1e-4:
                faces.append(tuple(i * sides + k for k in range(sides)))
    return add("lathe", verts, faces, mat, smooth)


def ball(centre, radius, mat, scale=(1, 1, 1), sides=16):
    sides = fewer(radius * 1.5, sides)
    bm = bmesh.new()
    bmesh.ops.create_uvsphere(bm, u_segments=sides, v_segments=sides // 2 + 2, radius=radius)
    for v in bm.verts:
        v.co = Vector(centre) + Vector([v.co[i] * scale[i] for i in range(3)])
    return finish(bm, "ball", mat, 60)


def loft(rings, mat, closed=True, caps=False, smooth=35, name="loft"):
    """Skins rings that have the same number of points."""
    n = len(rings[0])
    verts = [p for ring in rings for p in ring]
    faces = []
    for i in range(len(rings) - 1):
        for k in range(n if closed else n - 1):
            m = (k + 1) % n
            faces.append((i * n + k, i * n + m, (i + 1) * n + m, (i + 1) * n + k))
    if caps:
        faces.append(tuple(range(n))[::-1])
        faces.append(tuple((len(rings) - 1) * n + k for k in range(n)))
    return add(name, verts, faces, mat, smooth)


def rounded(x0, y0, x1, y1, radii, steps=8):
    """A rounded rectangle, anticlockwise from its lower left corner.

    `radii` is one number or four: lower left, lower right, upper right,
    upper left.
    """
    if not isinstance(radii, (list, tuple)):
        radii = [radii] * 4
    out = []
    corners = ((x0, y0, 180), (x1, y0, 270), (x1, y1, 0), (x0, y1, 90))
    for (x, y, start), r in zip(corners, radii):
        r = max(r, 1e-4)
        cx = x + r if x == x0 else x - r
        cy = y + r if y == y0 else y - r
        for k in range(steps + 1):
            t = math.radians(start + 90 * k / steps)
            out.append((cx + math.cos(t) * r, cy + math.sin(t) * r))
    return out


def prism(outline, place, depth, mat, bevel=0.0, smooth=35):
    """Extrudes a 2D outline. `place(u, v, d)` maps it to a point."""
    n = len(outline)
    a, b = depth
    verts = [place(u, v, a) for u, v in outline] + [place(u, v, b) for u, v in outline]
    faces = [(k, (k + 1) % n, n + (k + 1) % n, n + k) for k in range(n)]
    faces += [tuple(range(n))[::-1], tuple(range(n, 2 * n))]
    obj = add("prism", verts, faces, mat, smooth)
    if bevel:
        mod = obj.modifiers.new("bevel", "BEVEL")
        mod.width, mod.segments, mod.limit_method = bevel, 2, "ANGLE"
        mod.angle_limit = math.radians(40)
        apply(obj)
    return obj


def side(x):
    """Places a (z, y) outline on a plane across the vehicle at x + d."""
    return lambda u, v, d: (x + d, v, u)


def front(z):
    """Places an (x, y) outline on a plane at z + d."""
    return lambda u, v, d: (u, v, z + d)


def level(y):
    """Places an (x, z) outline at height y + d."""
    return lambda u, v, d: (u, y + d, v)


def apply(obj):
    graph = bpy.context.evaluated_depsgraph_get()
    mesh = bpy.data.meshes.new_from_object(obj.evaluated_get(graph))
    old = obj.data
    obj.modifiers.clear()
    obj.data = mesh
    bpy.data.meshes.remove(old)


def boolean(obj, others, kind="DIFFERENCE"):
    """Cuts (or intersects) `obj` with closed meshes, which are used up."""
    for other in others:
        mod = obj.modifiers.new("cut", "BOOLEAN")
        mod.operation, mod.object, mod.solver = kind, other, "EXACT"
        apply(obj)
        mesh = other.data
        bpy.data.objects.remove(other)
        bpy.data.meshes.remove(mesh)
    # A cut face takes the cutter's empty slot; give it the body's paint.
    if len(obj.data.materials) > 1:
        first = next(m for m in obj.data.materials if m)
        obj.data.materials.clear()
        obj.data.materials.append(first)
        for poly in obj.data.polygons:
            poly.material_index = 0
    return obj


def copy(obj, mat=None):
    new = obj.copy()
    new.data = obj.data.copy()
    bpy.context.collection.objects.link(new)
    if mat:
        new.data.materials.clear()
        new.data.materials.append(mat)
    return new


def inset(obj, depth, mat=None):
    """A copy moved in along its normals."""
    new = copy(obj, mat)
    normals = [v.normal.copy() for v in new.data.vertices]
    for v, n in zip(new.data.vertices, normals):
        v.co -= n * depth
    return new


def mirrored(obj):
    """The same part on the other side of the vehicle."""
    new = copy(obj)
    new.data.transform(Matrix.Scale(-1, 4, (1, 0, 0)))
    new.data.flip_normals()
    return new


def both(part, *args, **kw):
    """Builds a part on the left and mirrors it to the right."""
    obj = part(*args, **kw)
    return obj, mirrored(obj)


class Surface:
    """Finds points on a finished body, to lay seals, trim and lettering on."""

    def __init__(self, *objs):
        verts, faces = [], []
        for obj in objs:
            base = len(verts)
            verts += [v.co.copy() for v in obj.data.vertices]
            faces += [[base + i for i in p.vertices] for p in obj.data.polygons]
        self.tree = BVHTree.FromPolygons(verts, faces)

    def hit(self, start, direction, lift=0.0):
        point, normal, _, _ = self.tree.ray_cast(Vector(start), Vector(direction).normalized())
        if point is None:
            return None
        if normal.dot(Vector(direction)) > 0:
            normal = -normal
        return point + normal * lift

    def trace(self, path, direction, lift=0.0, step=0.03, closed=True):
        """Drops a path of points onto the surface, finely divided."""
        p = [Vector(q) for q in path]
        out = []
        for i in range(len(p) if closed else len(p) - 1):
            a, b = p[i], p[(i + 1) % len(p)]
            count = max(1, int((b - a).length / step))
            for k in range(count):
                q = self.hit(a.lerp(b, k / count), direction, lift)
                if q is not None and (not out or (q - out[-1]).length > 1e-4):
                    out.append(q)
        if not closed:
            q = self.hit(p[-1], direction, lift)
            if q is not None:
                out.append(q)
        return out


def lettering(text, size, place, mat, font=None, shear=0.0, bold=0.0, spacing=1.0, depth=0.002,
              fit=None, back=None):
    """Text centred on the origin of `place(u, v, d)`; `fit` caps its width.

    With `back`, the letters are solid from that depth up to `depth`.
    """
    data = bpy.data.curves.new("text", "FONT")
    data.body, data.size, data.shear = text, size, shear
    data.offset, data.space_character = bold, spacing
    data.align_x, data.align_y = "CENTER", "CENTER"
    data.resolution_u = 3
    if font:
        data.font = bpy.data.fonts.load(str(font), check_existing=True)
    obj = bpy.data.objects.new("text", data)
    bpy.context.collection.objects.link(obj)
    graph = bpy.context.evaluated_depsgraph_get()
    mesh = bpy.data.meshes.new_from_object(obj.evaluated_get(graph))
    bpy.data.objects.remove(obj)
    points = [v.co.copy() for v in mesh.vertices]
    faces = [tuple(p.vertices) for p in mesh.polygons]
    lo, hi = min(p.x for p in points), max(p.x for p in points)
    low, high = min(p.y for p in points), max(p.y for p in points)
    k = min(1, fit / (hi - lo)) if fit else 1
    verts = [place((p.x - (lo + hi) / 2) * k, (p.y - (low + high) / 2) * k, depth)
             for p in points]
    if back is not None:
        uses = {}
        for face in faces:
            for a, b in zip(face, face[1:] + face[:1]):
                uses[a, b] = True
        n = len(verts)
        verts += [place((p.x - (lo + hi) / 2) * k, (p.y - (low + high) / 2) * k, back) for p in points]
        walls = [(b, a, a + n, b + n) for a, b in uses if (b, a) not in uses]
        bpy.data.meshes.remove(mesh)
        return add("lettering", verts, faces + walls, mat, 40)
    bpy.data.meshes.remove(mesh)
    out = add("lettering", verts, faces, mat, 60)
    # Wind the thin sheet to face outward.
    origin, ahead = Vector(place(0, 0, 0)), Vector(place(0, 0, 1))
    normal = sum((p.normal * p.area for p in out.data.polygons), Vector())
    if normal.dot(ahead - origin) < 0:
        out.data.flip_normals()
    else:
        for poly in out.data.polygons:
            if poly.normal.dot(ahead - origin) < 0:
                poly.flip()
    return out


def clip(poly, inside, cross):
    out = []
    for i, p in enumerate(poly):
        q = poly[i - 1]
        if inside(p) != inside(q):
            out.append(cross(q, p))
        if inside(p):
            out.append(p)
    return out


def chevrons(x0, y0, x1, y1, stripe, lean, place, mat, first=0.0, depth=0.002, down=True):
    """Stripes that meet in a V at the middle of a rectangle."""
    half = (x1 - x0) / 2
    mid = (x0 + x1) / 2
    height = y1 - y0
    slope = lean if down else -lean
    k = -int(4 * height * abs(lean) / stripe) - 2
    objs = []
    while k * stripe * 2 < half + height * abs(lean) + stripe:
        a = first + k * stripe * 2
        b = a + stripe
        band = [(a, 0), (b, 0), (b + slope * height, height), (a + slope * height, height)]
        for edge, keep in ((0, 1), (half, -1)):
            def inside(p, edge=edge, keep=keep):
                return (p[0] - edge) * keep >= 0

            def cross(p, q, edge=edge):
                t = (edge - p[0]) / (q[0] - p[0])
                return (edge, p[1] + (q[1] - p[1]) * t)

            band = clip(band, inside, cross) if band else band
        if len(band) > 2:
            for flip in (1, -1):
                objs.append(add("stripe", [place(mid + flip * u, y0 + v, depth) for u, v in band],
                                [tuple(range(len(band)))], mat))
                want = Vector(place(0, 0, 1)) - Vector(place(0, 0, 0))
                if objs[-1].data.polygons and objs[-1].data.polygons[0].normal.dot(want) < 0:
                    objs[-1].data.flip_normals()
        k += 1
    return objs


def tyre(centre, radius, width, rim, mat, lugs=0, grooves=3, sides=60):
    """A tyre about the x axis, with grooves round it and optional lugs."""
    w = width / 2
    tread = [(radius - 0.018, -w * 0.93), (radius - 0.004, -w * 0.86)]
    for k in range(grooves):
        c = (-0.6 + 1.2 * k / max(1, grooves - 1)) * w if grooves > 1 else 0
        g = 0.055 * w + 0.002
        tread += [(radius, c - g), (radius - 0.012, c - g * 0.7), (radius - 0.012, c + g * 0.7),
                  (radius, c + g)]
    tread += [(radius - 0.004, w * 0.86), (radius - 0.018, w * 0.93)]
    wall = radius - rim
    left = [(rim, -w * 0.72), (rim + wall * 0.12, -w * 0.86), (rim + wall * 0.18, -w * 0.84),
            (rim + wall * 0.45, -w), (rim + wall * 0.70, -w * 0.985),
            (rim + wall * 0.73, -w * 1.005), (rim + wall * 0.76, -w * 0.98)]
    right = [(r, -d) for r, d in reversed(left)]
    profile = left + tread + right
    obj = lathe(profile, centre, (1, 0, 0), mat, sides, 40, closed=True)
    parts = [obj]
    for k in range(lugs):
        t = math.tau * k / lugs
        for s in (-1, 1):
            c = Vector(centre) + Vector((s * w * 0.89, math.cos(t) * (radius - 0.013),
                                         math.sin(t) * (radius - 0.013)))
            turn = Matrix.Rotation(t, 3, "X")
            parts.append(box(c - Vector((w * 0.1, 0.012, 0.011)), c + Vector((w * 0.1, 0.012, 0.011)),
                             mat, 0, 1, turn))
    return join(parts, "tyre")


def join(objs, name):
    objs = [o for o in objs if o]
    first = objs[0]
    mats = []
    bm = bmesh.new()
    smooths = []
    for obj in objs:
        for m in obj.data.materials:
            if m not in mats:
                mats.append(m)
        remap = [mats.index(m) for m in obj.data.materials] or [0]
        n = len(bm.faces)
        bm.from_mesh(obj.data)
        bm.faces.ensure_lookup_table()
        for f in bm.faces[n:]:
            f.material_index = remap[f.material_index] if f.material_index < len(remap) else 0
        smooths.append(obj.get("smooth", 35))
    obj = finish_keep(bm, name, mats)
    obj["smooth"] = max(set(smooths), key=smooths.count)
    for o in objs:
        mesh = o.data
        bpy.data.objects.remove(o)
        bpy.data.meshes.remove(mesh)
    return obj


def finish_keep(bm, name, mats):
    mesh = bpy.data.meshes.new(name)
    bm.to_mesh(mesh)
    bm.free()
    obj = bpy.data.objects.new(name, mesh)
    bpy.context.collection.objects.link(obj)
    for m in mats:
        mesh.materials.append(m)
    return obj


def preview(path, eye, look, lens=50, size=(960, 600), samples=24, sun=(0.5, 0.75, 0.6)):
    """Renders the scene in Cycles. Objects are in game axes until export."""
    scene = bpy.context.scene
    root = bpy.data.objects.new("root", None)
    bpy.context.collection.objects.link(root)
    parts = [o for o in scene.objects if o.type == "MESH"]
    for obj in parts:
        obj.matrix_world = TO_BLENDER
        shade(obj)
    ground = bpy.data.meshes.new("ground")
    ground.from_pydata([(-40, -40, 0), (40, -40, 0), (40, 40, 0), (-40, 40, 0)], [], [(0, 1, 2, 3)])
    floor = bpy.data.objects.new("ground", ground)
    grey = material("ground", 0x5C5B58, 0, 0.9)
    ground.materials.append(grey)
    bpy.context.collection.objects.link(floor)
    world = bpy.data.worlds.new("w")
    world.use_nodes = True
    world.node_tree.nodes["Background"].inputs[0].default_value = (0.55, 0.68, 0.9, 1)
    world.node_tree.nodes["Background"].inputs[1].default_value = 0.8
    scene.world = world
    lamp = bpy.data.lights.new("sun", "SUN")
    lamp.energy, lamp.angle = 3.5, 0.02
    light = bpy.data.objects.new("sun", lamp)
    d = TO_BLENDER.to_3x3() @ Vector(sun)
    light.rotation_euler = d.to_track_quat("Z", "Y").to_euler()
    bpy.context.collection.objects.link(light)
    cam = bpy.data.cameras.new("cam")
    cam.lens = lens
    camera = bpy.data.objects.new("cam", cam)
    bpy.context.collection.objects.link(camera)
    scene.camera = camera
    scene.render.engine = "CYCLES"
    scene.cycles.samples = samples
    scene.cycles.use_denoising = True
    scene.view_settings.view_transform = "Standard"
    scene.render.resolution_x, scene.render.resolution_y = size
    for i, (e, l) in enumerate(zip(eye, look)):
        e, l = TO_BLENDER.to_3x3() @ Vector(e), TO_BLENDER.to_3x3() @ Vector(l)
        camera.location = e
        camera.rotation_euler = (l - e).to_track_quat("-Z", "Y").to_euler()
        scene.render.filepath = f"{path}-{i}.png"
        bpy.ops.render.render(write_still=True)
    for obj in (floor, light, camera, root):
        bpy.data.objects.remove(obj)
    for obj in parts:
        obj.matrix_world = Matrix()


def shade(obj):
    """Smooth shading that keeps edges sharper than the object's limit."""
    mesh = obj.data
    limit = math.radians(obj.get("smooth", 35))
    bm = bmesh.new()
    bm.from_mesh(mesh)
    for f in bm.faces:
        f.smooth = True
    for e in bm.edges:
        e.smooth = len(e.link_faces) == 2 and e.calc_face_angle(4) < limit
    bm.to_mesh(mesh)
    bm.free()


def export(path, name, separate=()):
    """Writes a glb with one part per material and baked contact shading.

    Objects named in `separate` stay their own nodes, such as the tyres. An
    object's "tint" is a material to take the colour from, so shades of one
    finish share a part. A "paint" vector on each vertex is its own linear
    colour, for rust and grime that blend into the finish.
    """
    import json
    import struct

    import numpy as np

    objs = [o for o in bpy.context.scene.objects if o.type == "MESH" and o.data.polygons]
    groups = {}
    for obj in objs:
        shade(obj)
        mesh = obj.data
        mesh.calc_loop_triangles()
        pos = np.empty(len(mesh.vertices) * 3)
        mesh.vertices.foreach_get("co", pos)
        pos = pos.reshape(-1, 3)
        normals = np.empty(len(mesh.loops) * 3)
        mesh.corner_normals.foreach_get("vector", normals)
        normals = normals.reshape(-1, 3)
        paint = mesh.attributes.get("paint")
        for tri in mesh.loop_triangles:
            mat = mesh.materials[tri.material_index]
            tint = bpy.data.materials[obj["tint"]] if "tint" in obj else mat
            key = (obj.name if obj.name.split(".")[0] in separate else "", mat.name)
            g = groups.setdefault(key, [])
            for v, l in zip(tri.vertices, tri.loops):
                colour = tuple(round(c, 3) for c in paint.data[v].vector) if paint else tint.name
                g.append((*pos[v], *normals[l], colour))
    # Contact shading: how much of the sky each vertex sees past the vehicle.
    verts, faces = [], []
    for obj in objs:
        if obj.data.materials[0]["alpha"] < 1:
            continue
        base = len(verts)
        verts += [v.co.copy() for v in obj.data.vertices]
        faces += [[base + i for i in p.vertices] for p in obj.data.polygons]
    for q in ((-20, 0, -20), (20, 0, -20), (20, 0, 20), (-20, 0, 20)):
        verts.append(Vector(q))
    faces.append([len(verts) - 4 + i for i in range(4)])
    tree = BVHTree.FromPolygons(verts, faces)
    rng = random.Random(814)
    rays = []
    for i in range(20):
        z = (i + 0.5) / 20
        t = i * 2.399963 + rng.random() * 0.2
        r = math.sqrt(1 - z * z)
        rays.append((math.cos(t) * r, math.sin(t) * r, z))

    def seen(p, n):
        n = Vector(n)
        pick = Vector((0, 1, 0)) if abs(n.y) < 0.9 else Vector((1, 0, 0))
        u = n.cross(pick).normalized()
        v = n.cross(u)
        start = Vector(p) + n * 0.004
        blocked = 0.0
        total = 0.0
        for a, b, c in rays:
            total += c
            hit = tree.ray_cast(start, u * a + v * b + n * c, 0.9)
            if hit[0] is not None:
                blocked += c * (1 - hit[3] / 0.9)
        return 1 - 0.72 * blocked / total

    out = bytearray()
    doc = {"asset": {"version": "2.0", "generator": "First Contact original scene models"},
           "scene": 0, "scenes": [{"nodes": []}], "nodes": [], "meshes": [], "materials": [],
           "accessors": [], "bufferViews": []}
    index = {}
    count = 0

    def view(data, target, comp, kind, n, **extra):
        while len(out) % 4:
            out.append(0)
        doc["bufferViews"].append({"buffer": 0, "byteOffset": len(out), "byteLength": len(data),
                                   "target": target})
        out.extend(data)
        doc["accessors"].append({"bufferView": len(doc["bufferViews"]) - 1, "componentType": comp,
                                 "count": n, "type": kind, **extra})
        return len(doc["accessors"]) - 1

    nodes = {}
    for (own, mat_name), corners in sorted(groups.items()):
        mat = bpy.data.materials[mat_name]
        if mat_name not in index:
            index[mat_name] = len(doc["materials"])
            m = {"name": mat_name, "pbrMetallicRoughness": {
                "baseColorFactor": [1, 1, 1, round(mat["alpha"], 3)],
                "metallicFactor": round(mat["metal"], 3),
                "roughnessFactor": round(mat["rough"], 3)}}
            if any(mat["glow"]):
                m["emissiveFactor"] = [round(g, 3) for g in mat["glow"]]
            if mat["alpha"] < 1:
                m["alphaMode"], m["doubleSided"] = "BLEND", True
            doc["materials"].append(m)
        unique, order = {}, []
        for c in corners:
            key = tuple(round(x, 4) for x in c[:3]) + tuple(round(x, 2) for x in c[3:6]) + c[6:]
            order.append(unique.setdefault(key, len(unique)))
        pts = np.array([k[:6] for k in unique], dtype=np.float32)
        linear = np.array([k[6] if isinstance(k[6], tuple) else list(bpy.data.materials[k[6]]["linear"])
                           for k in unique])
        nor = pts[:, 3:]
        nor /= np.maximum(np.linalg.norm(nor, axis=1, keepdims=True), 1e-6)
        shade_of = np.array([seen(p[:3], p[3:]) if mat["alpha"] == 1 else 1.0 for p in pts])
        col = np.ones((len(pts), 4), dtype=np.float32)
        col[:, :3] = shade_of[:, None] * linear
        tri = np.array(order, dtype=np.uint32).reshape(-1, 3)
        good = (tri[:, 0] != tri[:, 1]) & (tri[:, 1] != tri[:, 2]) & (tri[:, 0] != tri[:, 2])
        tri = tri[good]
        # The game's asset test allows each face once.
        seen_faces, keep = set(), []
        for i, t in enumerate(tri):
            q = [tuple(pts[j, :3]) for j in t]
            key = min((q[0], q[1], q[2]), (q[1], q[2], q[0]), (q[2], q[0], q[1]))
            if len(set(q)) == 3 and key not in seen_faces:
                seen_faces.add(key)
                keep.append(i)
        tri = tri[keep]
        count += len(tri)
        p = pts[:, :3].astype(np.float32)
        prim = {"material": index[mat_name], "attributes": {
            "POSITION": view(p.tobytes(), 34962, 5126, "VEC3", len(p),
                             min=[float(x) for x in p.min(0)], max=[float(x) for x in p.max(0)]),
            "NORMAL": view(nor.astype(np.float32).tobytes(), 34962, 5126, "VEC3", len(p)),
            "COLOR_0": view((col * 65535 + 0.5).astype(np.uint16).tobytes(), 34962, 5123, "VEC4",
                            len(p), normalized=True)}}
        prim["indices"] = view(tri.astype(np.uint32).tobytes(), 34963, 5125, "SCALAR", tri.size)
        nodes.setdefault(own, []).append(prim)
    for own, prims in nodes.items():
        doc["scenes"][0]["nodes"].append(len(doc["nodes"]))
        doc["nodes"].append({"name": own or name, "mesh": len(doc["meshes"])})
        doc["meshes"].append({"name": own or name, "primitives": prims})
    while len(out) % 4:
        out.append(0)
    doc["buffers"] = [{"byteLength": len(out)}]
    text = json.dumps(doc, separators=(",", ":")).encode()
    text += b" " * (-len(text) % 4)
    with open(path, "wb") as f:
        f.write(struct.pack("<4sII", b"glTF", 2, 28 + len(text) + len(out)))
        f.write(struct.pack("<I4s", len(text), b"JSON") + text)
        f.write(struct.pack("<I4s", len(out), b"BIN\0") + out)
    print(f"{path}: {28 + len(text) + len(out)} bytes, {count} triangles, "
          f"{sum(len(p) for p in nodes.values())} parts")
