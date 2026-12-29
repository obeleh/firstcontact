#!/usr/bin/env python3
"""Generate assets/temple-rock.glb: the Poly Haven Rock 07 scan (assets/rock.glb)
with its warm red-brown albedo turned into the Temple's damp, lichened
grey-green granite. Geometry, normals and roughness are unchanged.

Run from the repository root: uv run --with pillow python scripts/make-temple-rock.py
"""
import io
import json
import struct
from pathlib import Path

from PIL import Image, ImageChops, ImageFilter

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


diff_img = next(im for im in gltf["images"] if im["name"].endswith("_diff"))
src = Image.open(io.BytesIO(view(diff_img["bufferView"]))).convert("RGB")
# Keep the scan's light and shade, drop its hue: luminance, slightly
# flattened so the stone stays matte, then a cool grey-green granite tint.
lum = src.convert("L").point(lambda p: int(58 + p * 0.78))
grey = Image.merge("RGB", [lum.point(lambda p, k=k: min(255, int(p * k))) for k in (0.9, 0.94, 0.9)])
# Lichen and moss in the scan's crevices: a blurred cavity mask (dark
# areas of the scan) tinted olive and laid in softly.
cavity = ImageChops.invert(lum).filter(ImageFilter.GaussianBlur(6)).point(lambda p: max(0, min(255, (p - 120) * 3)))
moss = Image.new("RGB", src.size, (92, 110, 62))
out = Image.composite(moss, grey, cavity.point(lambda p: int(p * 0.6)))
buf = io.BytesIO()
out.save(buf, "JPEG", quality=90)
new = buf.getvalue()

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

# Rebuild the binary chunk with the new diffuse in place of the old.
chunks, offset = [], 0
for i, v in enumerate(gltf["bufferViews"]):
    payload = new if i == diff_img["bufferView"] else view(i)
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
