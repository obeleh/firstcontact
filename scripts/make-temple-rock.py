#!/usr/bin/env python3
"""Generate assets/temple-rock.glb: the Poly Haven Rock 07 scan (assets/rock.glb)
with its warm red-brown albedo turned into the Temple's damp, lichened
grey-green granite. Geometry, normals and roughness are unchanged.

Run from the repository root: uv run --with pillow --with numpy --with scipy python scripts/make-temple-rock.py
"""
import io
import math
import json
import struct
from pathlib import Path

import numpy as np
from PIL import Image, ImageChops, ImageFilter
from scipy.ndimage import distance_transform_edt, gaussian_filter, sobel

SRC, OUT = Path("assets/rock.glb"), Path("assets/temple-rock.glb")
data = SRC.read_bytes()
jlen = struct.unpack("<I", data[12:16])[0]
gltf = json.loads(data[20:20 + jlen])
bin_off = 20 + jlen
blen = struct.unpack("<I", data[bin_off:bin_off + 4])[0]
blob = bytearray(data[bin_off + 8:bin_off + 8 + blen])


def view(i):
    v = gltf["bufferViews"][i]
    return bytes(blob[v.get("byteOffset", 0):v.get("byteOffset", 0) + v["byteLength"]])


def smear_mask(img):
    """Much of the decimated scan maps onto smeared, streaky texture padding
    that drew bright zig-zag bands across the rocks. Find it by its strongly
    one-directional gradients: natural grain has no single direction."""
    lum = np.asarray(img.convert("L"), np.float32)
    gx, gy = sobel(lum, 1), sobel(lum, 0)
    jxx, jyy, jxy = (gaussian_filter(a, 5) for a in (gx * gx, gy * gy, gx * gy))
    root = np.sqrt(np.maximum((jxx - jyy) ** 2 + 4 * jxy ** 2, 0))
    coherence = root / np.maximum(jxx + jyy, 1e-3)
    return gaussian_filter(np.clip((coherence - 0.35) / 0.3, 0, 1), 4)[..., None]


def fringe_source(smear, depth=28):
    """The good scan data has a pale fringe where the bake ran out, and the
    mesh's UV seams run along it: index every texel within `depth` of the
    smear to the nearest texel deeper inside, so the fringe is overwritten."""
    good = smear[..., 0] < 0.15
    dist = distance_transform_edt(good)
    _, (iy, ix) = distance_transform_edt(dist < depth, return_indices=True)
    keep = ~good | (dist >= depth)
    yy, xx = np.indices(good.shape)
    return np.where(keep, yy, iy), np.where(keep, xx, ix)


def refill(img, smear, flat=None, gain=1.2):
    """Replace the smears with the scan's own fine grain, tiled from a richly
    detailed patch, over a broad blur (or a flat value for normal maps)."""
    px = np.asarray(img, np.float32)
    px = px[FRINGE]
    h, w = px.shape[:2]
    blur = lambda a, r: np.stack([gaussian_filter(a[..., c], r) for c in range(3)], axis=2)  # noqa: E731
    detail = px - blur(px, 2.5)
    patch = detail[int(h * 0.55):int(h * 0.55) + 160, int(w * 0.37):int(w * 0.37) + 160]
    tile = np.concatenate([patch, patch[:, ::-1]], axis=1)
    tile = np.concatenate([tile, tile[::-1]], axis=0)
    tiles = np.tile(tile, (h // 320 + 1, w // 320 + 1, 1))[:h, :w]
    base = blur(px, 20) if flat is None else np.broadcast_to(np.float32(flat), px.shape)
    out = px * (1 - smear) + (base + gain * tiles) * smear
    return Image.fromarray(np.clip(out, 0, 255).astype(np.uint8))


diff_img = next(im for im in gltf["images"] if im["name"].endswith("_diff"))
src = Image.open(io.BytesIO(view(diff_img["bufferView"]))).convert("RGB")
# Keep the scan's light and shade, drop its hue: luminance, slightly
# flattened so the stone stays matte, then a cool grey-green granite tint.
smear = smear_mask(src)
FRINGE = fringe_source(smear)
src = refill(src, smear)
lum = src.convert("L").point(lambda p: int(58 + p * 0.78))
grey = Image.merge("RGB", [lum.point(lambda p, k=k: min(255, int(p * k))) for k in (0.9, 0.94, 0.9)])
# Lichen and moss in the scan's crevices: a blurred cavity mask (dark
# areas of the scan) tinted olive and laid in softly.
cavity = ImageChops.invert(lum).filter(ImageFilter.GaussianBlur(6)).point(lambda p: max(0, min(255, (p - 120) * 3)))
moss = Image.new("RGB", src.size, (92, 110, 62))
out = Image.composite(moss, grey, cavity.point(lambda p: int(p * 0.6)))
buf = io.BytesIO()
out.save(buf, "JPEG", quality=90)
new = {diff_img["bufferView"]: buf.getvalue()}
# The same smears in the normal map lit as bright creases: flatten them to
# the surface normal under the scan's own fine bumps.
nor_img = next(im for im in gltf["images"] if "_nor" in im["name"])
nor = refill(Image.open(io.BytesIO(view(nor_img["bufferView"]))).convert("RGB"), smear, flat=(128, 128, 255), gain=0.8)
buf = io.BytesIO()
nor.save(buf, "JPEG", quality=92)
new[nor_img["bufferView"]] = buf.getvalue()

# The scan's vertex colours are a dark, faintly red occlusion bake that
# multiplies the albedo: grey it and lift it, so only the cavities darken.
prim = gltf["meshes"][0]["primitives"][0]["attributes"]
acc = gltf["accessors"][prim["COLOR_0"]]
cv = gltf["bufferViews"][acc["bufferView"]]
start = cv.get("byteOffset", 0) + acc.get("byteOffset", 0)
stride = cv.get("byteStride", 4)
for i in range(acc["count"]):
    o = start + i * stride
    r_, g_, b_ = blob[o], blob[o + 1], blob[o + 2]
    ao = int(150 + 105 * (0.3 * r_ + 0.59 * g_ + 0.11 * b_) / 255)
    blob[o], blob[o + 1], blob[o + 2] = ao, ao, ao

# The decimated scan has large faces whose UVs stretch across a fifth to
# all of the atlas, through smeared padding and across its wrap: they drew
# pale zig-zag bands over the rocks. Give each such face its own vertices
# and project it onto a richly grained patch of the scan instead.
prim = gltf["meshes"][0]["primitives"][0]
attrs = {k: gltf["accessors"][i] for k, i in prim["attributes"].items()}
layout = {"COLOR_0": (np.uint8, 4), "POSITION": (np.float32, 3), "NORMAL": (np.float32, 3), "TEXCOORD_0": (np.float32, 2)}


def read(acc, dtype, n):
    v = gltf["bufferViews"][acc["bufferView"]]
    o = v.get("byteOffset", 0) + acc.get("byteOffset", 0)
    return np.frombuffer(bytes(blob[o:o + acc["count"] * n * np.dtype(dtype).itemsize]), dtype).reshape(-1, n).copy()


cols = {k: read(attrs[k], *layout[k]) for k in layout}
iacc = gltf["accessors"][prim["indices"]]
tris = read(iacc, np.uint16, 1).reshape(-1, 3).astype(np.int64)
uv, pos = cols["TEXCOORD_0"], cols["POSITION"]
span = np.ptp(uv[tris], axis=1).max(axis=1)
cen = uv[tris].mean(axis=1)
sh, sw = smear.shape[:2]
smeared = smear[np.clip((cen[:, 1] % 1) * sh, 0, sh - 1).astype(int), np.clip((cen[:, 0] % 1) * sw, 0, sw - 1).astype(int), 0]
# So many faces stretch or land in smears that the scan's layout is beyond
# repair: map every face anew.
bad = np.arange(len(tris))
# Map them round the rock's long (z) axis: one continuous cylindrical
# projection, its circumference a whole number of tiles so the wrap line
# meets itself, onto a seamless tile cut from the scan's best grain.
CY, RADIUS, TILES = 0.07, 0.09, 6
D = TILES / (2 * math.pi * RADIUS)
rows = {k: [] for k in layout}
for t in bad:
    p3 = pos[tris[t]]
    ang = np.arctan2(p3[:, 1] - CY, p3[:, 0])
    if np.ptp(ang) > math.pi:
        ang = np.where(ang < 0, ang + 2 * math.pi, ang)
    n = np.cross(p3[1] - p3[0], p3[2] - p3[0])
    cap = abs(n[2]) > 0.8 * np.linalg.norm(n)  # the ends: a flat projection
    for c in range(3):
        for k in layout:
            rows[k].append(cols[k][tris[t, c]])
        rows["TEXCOORD_0"][-1] = (np.float32((p3[c, 0] * D, p3[c, 1] * D)) if cap
                                  else np.float32((ang[c] * RADIUS * D, p3[c, 2] * D)))
        tris[t, c] = len(uv) + len(rows["POSITION"]) - 1
for k in layout:
    cols[k] = np.vstack([cols[k], np.array(rows[k], cols[k].dtype)])
print(f"reprojected {len(bad)} stretched faces")
mesh_views = {}
for k in layout:
    attrs[k]["count"] = len(cols[k])
    mesh_views[attrs[k]["bufferView"]] = cols[k].tobytes()
pos = cols["POSITION"]
attrs["POSITION"]["min"], attrs["POSITION"]["max"] = pos.min(0).tolist(), pos.max(0).tolist()
# The reprojected faces get their own primitive and a material without the
# normal map: its tangent-space bumps belong to the scan's own UV layout,
# and on the new projection they lit each face as a hard facet.
keep = np.ones(len(tris), bool)
keep[bad] = False
mesh_views[iacc["bufferView"]] = tris[keep].astype(np.uint16).tobytes()
iacc["count"] = int(keep.sum()) * 3
gltf["bufferViews"].append({"buffer": 0, "byteOffset": 0, "byteLength": 0, "target": 34963})
mesh_views[len(gltf["bufferViews"]) - 1] = tris[bad].astype(np.uint16).tobytes()
gltf["accessors"].append({"bufferView": len(gltf["bufferViews"]) - 1, "componentType": 5123,
                          "count": len(bad) * 3, "type": "SCALAR"})
smooth = json.loads(json.dumps({k: v for k, v in gltf["materials"][prim.get("material", 0)].items() if k != "normalTexture"}))
# Its own albedo and relief: weathered granite grown from periodic noise,
# so the tile meets itself on every edge and nothing of the scan's baked
# facets comes along.
grain = np.random.default_rng(7)
N_ = 512
def octave(sigma, amp):
    return amp * gaussian_filter(grain.standard_normal((N_, N_)), sigma, mode="wrap") * sigma
height = octave(48, 1.0) + octave(16, 0.7) + octave(5, 0.45) + octave(1.6, 0.35)
height = (height - height.mean()) / height.std()
speck = gaussian_filter(grain.standard_normal((N_, N_)), 0.7, mode="wrap")
speck = (speck - speck.mean()) / speck.std()
mean = np.asarray(out.convert("RGB"), np.float32).reshape(-1, 3).mean(0)
lichen = np.clip(gaussian_filter(grain.standard_normal((N_, N_)), 22, mode="wrap") * 22 - 0.9, 0, 1)[..., None]
alb = mean * (1 + 0.1 * height[..., None] + 0.07 * speck[..., None])
alb += (speck > 1.9)[..., None] * 38 - (speck < -2.1)[..., None] * 30  # quartz and mica
alb = alb * (1 - 0.35 * lichen) + lichen * 0.35 * np.array([150, 148, 118])
tile = Image.fromarray(np.clip(alb, 0, 255).astype(np.uint8))
relief = height * 0.6 + speck * 0.15
gx = sobel(relief, 1, mode="wrap") * 0.5
gy = sobel(relief, 0, mode="wrap") * 0.5
nz = 1 / np.sqrt(1 + gx * gx + gy * gy)
nrm = np.stack([-gx * nz, gy * nz, nz], -1) * 127.5 + 127.5
def embed(img, name, fmt):
    buf = io.BytesIO()
    img.save(buf, fmt, quality=90)
    gltf["bufferViews"].append({"buffer": 0, "byteOffset": 0, "byteLength": 0})
    mesh_views[len(gltf["bufferViews"]) - 1] = buf.getvalue()
    gltf["images"].append({"name": name, "bufferView": len(gltf["bufferViews"]) - 1,
                           "mimeType": "image/" + fmt.lower()})
    gltf["textures"].append({"sampler": 0, "source": len(gltf["images"]) - 1})
    return len(gltf["textures"]) - 1
smooth["normalTexture"] = {"index": embed(Image.fromarray(nrm.astype(np.uint8)), "rock_07_tile_nor", "PNG"), "scale": 0.8}
smooth["pbrMetallicRoughness"].pop("metallicRoughnessTexture", None)
smooth["pbrMetallicRoughness"]["roughnessFactor"] = 0.9
smooth["pbrMetallicRoughness"]["baseColorTexture"] = {"index": embed(tile, "rock_07_tile", "JPEG")}
gltf["materials"].append(smooth)
prim2 = dict(prim, indices=len(gltf["accessors"]) - 1, material=len(gltf["materials"]) - 1)
prim.setdefault("material", 0)
gltf["meshes"][0]["primitives"] = [prim2]
# The scan's own maps are no longer sampled by any face: keep them as a
# texel each, so the indices hold and nothing large is loaded.
for im in gltf["images"][:3]:
    buf = io.BytesIO()
    Image.new("RGB", (1, 1), (128, 128, 255)).save(buf, "PNG")
    mesh_views[im["bufferView"]] = buf.getvalue()
    im["mimeType"] = "image/png"
new.update(mesh_views)

# Rebuild the binary chunk with the new diffuse in place of the old.
chunks, offset = [], 0
for i, v in enumerate(gltf["bufferViews"]):
    payload = new.get(i) or view(i)
    pad = (-offset) % 4
    chunks.append(b"\0" * pad)
    offset += pad
    v["byteOffset"], v["byteLength"] = offset, len(payload)
    chunks.append(payload)
    offset += len(payload)
blob = b"".join(chunks)
blob += b"\0" * ((-len(blob)) % 4)
gltf["buffers"][0]["byteLength"] = len(blob)
for m in gltf["materials"]:
    m["name"] = "temple_rock"
js = json.dumps(gltf, separators=(",", ":")).encode()
js += b" " * ((-len(js)) % 4)
glb = struct.pack("<4sII", b"glTF", 2, 12 + 8 + len(js) + 8 + len(blob))
glb += struct.pack("<I4s", len(js), b"JSON") + js + struct.pack("<I4s", len(blob), b"BIN\0") + blob
OUT.write_bytes(glb)
print(f"{OUT}: {len(glb)} bytes")
