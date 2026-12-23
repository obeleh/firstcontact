"""Private per-server staging. The game reads the selected layout on next boot."""
import hashlib
import json
import os
from pathlib import Path
import re
import shutil
import stat
import struct
import tempfile
import threading
import zipfile
import zlib

LIMIT = 128 * 1024**2
busy = threading.Lock()


class LayoutError(ValueError):
    """A layout problem the uploader can fix. The message is shown to them (#181)."""


def unpack(source, root, level):
    expected = f"assets/maps/{level}.map.json"
    seen = set()
    remaining = 256 * 1024**2
    # Bound central-directory memory before ZipFile builds its entry list.
    # This package format excludes ZIP64, split archives and archive comments.
    if source.seek(0, 2) < 22:
        raise ValueError
    source.seek(-22, 2)
    magic, disk, start, count, total, size, offset, comment = struct.unpack("<4s4H2LH", source.read(22))
    if (magic != b"PK\x05\x06" or disk or start or count != total or total > 1024
            or comment or size > 512 * 1024 or offset + size != source.tell() - 22):
        raise ValueError
    with zipfile.ZipFile(source) as archive:
        if len(archive.filelist) > 1024:
            raise ValueError
        for item in archive.infolist():
            name = item.orig_filename
            parts = name.removesuffix("/").split("/")
            if (len(parts) > 10 or len(name) > 220 or parts[0] != "assets"
                    or any(not re.fullmatch(r"[a-zA-Z0-9_][a-zA-Z0-9_.-]*", p) for p in parts)
                    or name.lower() in seen or item.flag_bits & 1
                    or item.compress_type not in (zipfile.ZIP_STORED, zipfile.ZIP_DEFLATED)
                    or stat.S_IFMT(item.external_attr >> 16) not in (0, stat.S_IFREG, stat.S_IFDIR)):
                raise ValueError
            seen.add(name.lower())
            if item.is_dir():
                continue
            path = root / name
            if name != expected and path.suffix.lower() not in {".glb", ".jpg", ".jpeg", ".png", ".webp", ".ktx2"}:
                raise ValueError
            remaining -= item.file_size
            if remaining < 0 or not 0 < item.file_size <= (8 if name == expected else 64) * 1024**2:
                raise ValueError
            path.parent.mkdir(parents=True, exist_ok=True)
            with archive.open(item) as src, path.open("xb") as dst:
                shutil.copyfileobj(src, dst, 65536)
                if dst.tell() != item.file_size:
                    raise ValueError
    return check_layout(root / expected, level)


def pin_scene(path):
    # Only the single self-contained scene can be requested by clients.
    with path.open("rb") as f:
        header = f.read(20)
        if len(header) != 20:
            raise ValueError
        magic, version, total, size, kind = struct.unpack("<4sIII4s", header)
        if (magic != b"glTF" or version != 2 or total != path.stat().st_size
                or kind != b"JSON" or size > 4 * 1024**2 or size + 28 > total):
            raise ValueError
        doc = json.loads(f.read(size).decode("utf8"))
        if not isinstance(doc, dict):
            raise ValueError
        scenes, buffers, images = doc.get("scenes"), doc.get("buffers"), doc.get("images", [])
        if (not isinstance(doc.get("asset"), dict) or doc["asset"].get("version") != "2.0"
                or not isinstance(scenes, list) or not scenes or not isinstance(scenes[0], dict)
                or not isinstance(buffers, list) or len(buffers) != 1
                or not isinstance(buffers[0], dict) or "uri" in buffers[0]
                or not isinstance(images, list)
                or any(not isinstance(i, dict) or "uri" in i or type(i.get("bufferView")) is not int
                       or i["bufferView"] < 0 for i in images)):
            raise ValueError
        chunk = f.read(8)
        if len(chunk) != 8 or chunk[4:] != b"BIN\0" or int.from_bytes(chunk[:4], "little") + size + 28 != total:
            raise ValueError
        f.seek(0)
        return "fc-" + hashlib.file_digest(f, "sha256").hexdigest() + ".glb"


def check_layout(layout, level):
    name = f"{level}.map.json"
    if not layout.is_file():
        raise LayoutError(f"The package has no assets/maps/{name}.")
    raw = layout.read_bytes()
    try:
        data = json.loads(raw.decode("utf8"))
    except UnicodeDecodeError:
        raise LayoutError(f"{name} is not UTF-8 text.") from None
    except json.JSONDecodeError as error:
        raise LayoutError(f"{name} is not valid JSON: {error.msg} at line {error.lineno}.") from None
    if not isinstance(data, dict):
        raise LayoutError(f"{name} must be a JSON object.")
    if data.get("schema") != 2:
        raise LayoutError(f"{name} must use schema 2.")
    if data.get("id") != level:
        raise LayoutError(f'{name} must have "id": "{level}" for this server.')
    if not all(isinstance(data.get(k), list) for k in ("solids", "scenery", "spawns")):
        raise LayoutError(f"{name} needs solids, scenery and spawns lists.")
    if len(data["spawns"]) != 4:
        raise LayoutError(f"{name} has {len(data['spawns'])} spawns. It needs exactly 4.")
    if max(len(data["solids"]), len(data["scenery"])) > 8192:
        raise LayoutError(f"{name} has more than 8192 solids or scenery items.")
    stations = data.get("stations", [])
    if not isinstance(stations, list) or len(stations) > 4 or (level != "range" and stations):
        raise LayoutError("Training stations are only allowed on the range, at most 4.")
    for i, spawn in enumerate(data["spawns"]):
        pos, yaw = (spawn.get("pos"), spawn.get("yaw")) if isinstance(spawn, dict) else (None, None)
        if (not isinstance(pos, list) or len(pos) != 2
                or not all(type(v) in (int, float) and abs(v) <= 2000 for v in pos)
                or type(yaw) not in (int, float) or not abs(yaw) <= 1000):
            raise LayoutError(f"Spawn {i} needs \"pos\": [x, z] within 2000 m of the origin and a numeric yaw.")
    scene = data.get("visual_scene")
    if scene is not None:
        if (not isinstance(scene, str) or not scene.lower().endswith(".glb")
                or any(not re.fullmatch(r"[a-zA-Z0-9_][a-zA-Z0-9_.-]*", part) for part in scene.split("/"))):
            raise LayoutError("visual_scene must be a .glb path under assets/ using letters, digits, _, . and -.")
        if not (layout.parent.parent / scene).is_file():
            raise LayoutError(f"visual_scene assets/{scene} is not in the upload. Upload a ZIP that includes it.")
        source = layout.parent.parent / scene
        try:
            name = pin_scene(source)
        except (ValueError, UnicodeError):
            raise LayoutError(f"assets/{scene} must be a self-contained GLB 2.0 file with embedded buffers and images.") from None
        target = layout.parent.parent / name
        if source != target:
            if target.exists():
                raise ValueError
            source.rename(target)
        data["visual_scene"] = name
        raw = json.dumps(data, separators=(",", ":"), allow_nan=False).encode()
        if len(raw) > 8 * 1024**2:
            raise LayoutError("The layout exceeds 8 MiB.")
        layout.write_bytes(raw)
    return hashlib.sha256(raw).hexdigest()


def stage(stream, length, server, level, raw=False):
    key = hashlib.sha256(server["token"].encode()).hexdigest()
    directory = Path(os.environ["FC_PACKAGES"]) / key / level
    directory.mkdir(parents=True, exist_ok=True)
    with tempfile.TemporaryDirectory(dir=directory) as tmp:
        folder = Path(tmp)
        with tempfile.TemporaryFile(dir=directory) as archive:
            while length:
                chunk = stream.read(min(length, 65536))
                if not chunk:
                    raise ValueError
                archive.write(chunk)
                length -= len(chunk)
            if raw:
                layout = folder / "assets" / "maps" / f"{level}.map.json"
                layout.parent.mkdir(parents=True)
                archive.seek(0)
                layout.write_bytes(archive.read())
                revision = check_layout(layout, level)
            else:
                revision = unpack(archive, folder, level)
        # One pending package per map. Publish only after every file is written.
        pointer = directory / "current"
        old = pointer.readlink() if pointer.is_symlink() else None
        published = directory / ("package-" + os.urandom(16).hex())
        folder.rename(published)
        try:
            link = directory / (published.name + ".link")
            link.symlink_to(published.name)
            link.replace(pointer)
        except OSError:
            link.unlink(missing_ok=True)
            shutil.rmtree(published, ignore_errors=True)
            raise
        if old and re.fullmatch("package-[a-f0-9]{32}", str(old)):
            shutil.rmtree(directory / old, ignore_errors=True)
        return revision


def upload(request, server, level, respond):
    length = int(request.headers.get("Content-Length", "0"))
    mime = request.headers.get_content_type()
    raw = mime == "application/json"
    if mime not in ("application/zip", "application/json") or request.headers.get("Transfer-Encoding"):
        return respond(request, 415, {"error": "Choose a .map.json or ZIP file."})
    if not 0 < length <= (8 * 1024**2 if raw else LIMIT):
        return respond(request, 413, {"error": "Maximum size is 8 MiB for JSON or 128 MiB for ZIP."})
    if not busy.acquire(False):
        return respond(request, 429, {"error": "Another upload is running. Try again shortly."})
    try:
        request.connection.settimeout(30)
        revision = stage(request.rfile, length, server, level, raw)
    except LayoutError as error:
        return respond(request, 400, {"error": str(error)})
    except (ValueError, RecursionError, EOFError, zipfile.BadZipFile, zlib.error, FileExistsError, NotADirectoryError):
        return respond(request, 400, {"error": f"Check the {level} package. ZIPs may only hold assets/maps/{level}.map.json and textures or GLB files under assets/."})
    except OSError:
        return respond(request, 503, {"error": "Could not store the package. Please retry."})
    finally:
        busy.release()
    return respond(request, 201, {"revision": revision})
