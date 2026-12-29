#!/usr/bin/env python3
"""Generate assets/temple-rock.glb: the Poly Haven Rock 07 scan (assets/rock.glb)
with its warm red-brown albedo turned into the Temple's damp, lichened
grey-green granite. Geometry, normals and roughness are unchanged.

Run from the repository root: uv run --with pillow --with numpy --with scipy python scripts/make-temple-rock.py
"""
import io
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
bad = np.nonzero(span > 0.12)[0]
PATCH, SCALE = np.float32((0.44, 0.72)), 0.55
rows = {k: [] for k in layout}
for t in bad:
    p3 = pos[tris[t]]
    n = np.cross(p3[1] - p3[0], p3[2] - p3[0])
    a, b_ = [k for k in range(3) if k != int(np.argmax(np.abs(n)))]
    for c in range(3):
        for k in layout:
            rows[k].append(cols[k][tris[t, c]])
        rows["TEXCOORD_0"][-1] = PATCH + SCALE * np.float32((p3[c, a], p3[c, b_]))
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
mesh_views[iacc["bufferView"]] = tris.astype(np.uint16).tobytes()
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
