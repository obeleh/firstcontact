# /// script
# requires-python = ">=3.10"
# dependencies = ["pillow>=10.1"]
# ///
"""Pack a shot into a portable offline inspector with one image per clock step."""

import argparse
import base64
import io
import json
import sys
from pathlib import Path

from PIL import Image

sys.dont_write_bytecode = True
from metrics import analyze, load


def jpeg(path, width):
    with Image.open(path) as image:
        image.thumbnail((width, width))
        buf = io.BytesIO()
        image.convert("RGB").save(buf, "JPEG", quality=91)
    return base64.b64encode(buf.getvalue()).decode("ascii")


def pack(
    directory,
    out,
    *,
    shot=0,
    torso=Path("assets/kit/torso.glb"),
    width=1280,
    actor=None,
):
    tracks = load(directory, shot, torso)
    if actor is not None and actor not in tracks:
        raise ValueError(f"No actor {actor}. Choose from {sorted(tracks)}")
    out.mkdir(exist_ok=True, parents=True)
    for key, rows in tracks.items():
        analyze(rows)
        with (out / f"actor-{key}.jsonl").open("w") as f:
            for row in rows:
                print(json.dumps(row, separators=(",", ":"), allow_nan=False), file=f)
                marks = row["metrics"]["events"]
                if marks:
                    print(f"{key}  #{row['frame']}  {', '.join(marks)}")
    frames = [jpeg(directory / r["image"], width) for r in next(iter(tracks.values()))]
    page = Path(__file__).with_name("inspector.html").read_text()
    data = {"frames": frames, "tracks": tracks, "actor": actor or min(tracks)}
    payload = json.dumps(data, separators=(",", ":"), allow_nan=False).replace(
        "<", r"\u003c"
    )
    (out / "index.html").write_text(page.replace("/*DATA*/", payload))
    print(out / "index.html")
    return tracks


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("directory", type=Path)
    parser.add_argument("out", type=Path)
    parser.add_argument("--actor", type=int, help="initial actor ID")
    parser.add_argument("--shot", type=int, default=0)
    parser.add_argument("--width", type=int, default=1280)
    parser.add_argument("--torso", type=Path, default=Path("assets/kit/torso.glb"))
    pack(**vars(parser.parse_args()))
