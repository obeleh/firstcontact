# /// script
# requires-python = ">=3.11"
# dependencies = ["pillow>=10.1"]
# ///
"""Render two entire Git commits with identical muted, fixed-clock inputs."""

import argparse
import fcntl
import hashlib
import json
import os
import re
import subprocess as sp
import sys
import tempfile
from pathlib import Path

from PIL import Image, ImageDraw, ImageFont

ROOT = Path(__file__).resolve().parents[2]
sys.path.insert(0, str(ROOT / "tools/animation-audit"))
sys.dont_write_bytecode = True
from audit import pack
from review import compare, index, synchronized

SLOT = Path.home() / "sjuul/fc-characters/tmp/scripts/gpu-slot.sh"
LABELS = ("baseline", "candidate")


def revision(ref):
    return sp.check_output(
        ["git", "rev-parse", "--verify", "--end-of-options", ref + "^{commit}"],
        cwd=ROOT,
        text=True,
    ).strip()


def build(sha, dest):
    # Protect the copy out of the private target directory from another A/B.
    with (ROOT / "tmp/animation-build.lock").open("a") as lock:
        fcntl.flock(lock, fcntl.LOCK_EX)
        sp.run([ROOT / "scripts/animation-audit/build.sh", sha, dest], check=True)
    return sp.check_output(
        ["scripts/background-app.sh", "./first-contact"], cwd=dest, text=True
    ).strip()


def fingerprint(tree):
    with (tree / "first-contact").open("rb") as binary:
        return hashlib.file_digest(binary, "sha256").hexdigest()


def settings():
    text = (ROOT / "settings.cfg").read_text()
    if re.findall(r"(?im)^\s*volume\s*=\s*(.*?)\s*$", text) != ["0"]:
        raise ValueError("This capture requires volume = 0 in settings.cfg")
    return text


def capture(directory, tree, binary, cfg, inputs, map_slug="range"):
    directory.mkdir()
    if tree != ROOT:
        (tree / "settings.cfg").write_text(cfg)
    elif settings() != cfg:
        raise ValueError("Settings changed before capture")
    # Pass no inherited game controls (including FC_FACE or FC_SHOT_F5).
    env = {k: v for k, v in os.environ.items() if not k.startswith("FC_")}
    env.update(inputs, FC_SHOT_DIR=str(directory), GPU_SLOTS="4")
    with (directory / "game.log").open("wb") as log:
        # Keep the watchdog inside the slot so a timeout releases the slot.
        result = sp.run(
            [
                SLOT,
                sys.executable,
                ROOT / "scripts/animation-audit/watch_capture.py",
                binary,
                "--map",
                map_slug,
            ],
            cwd=tree,
            env=env,
            stdout=log,
            stderr=sp.STDOUT,
            check=False,
        )
    if result.returncode:
        tail = (directory / "game.log").read_text(errors="replace").splitlines()[-12:]
        raise RuntimeError(
            f"{directory.name} exited {result.returncode}\n" + "\n".join(tail)
        )
    if (tree / "settings.cfg").read_text() != cfg:
        raise RuntimeError("Capture changed settings")


def controls(turns, distance, pitch, frames, first=0, **extra):
    return dict(
        FC_SHOT=f"0,0,0,0,{pitch};" * len(turns.split(";")),
        FC_SHOT_GAIT=f"0,1.75,0,{distance}",
        FC_SHOT_1440P="1",
        FC_SHOT_OFFSCREEN="1",
        FC_SHOT_SETTLE=str(frames + 150),
        FC_SHOT_FRAMES=str(frames),
        FC_ANIMATION_TRACE="1",
        FC_PARADE_FIRST=str(first),
        FC_PARADE_COUNT="1",
        FC_PARADE_TURN=turns,
        **extra,
    )


CASES = {
    "death": controls(
        "150",
        3.2,
        -12,
        36,
        FC_PARADE_X="-0.9",
        FC_PARADE_DEATH="24",
        FC_PARADE_FALL="chest,0",
    ),
    "walk": controls(
        "270",
        3.5,
        -7,
        48,
        FC_PARADE_X="-0.6",
        FC_PARADE_PLAN="0.4:0:0;0.7:1.4:0;0.5:0:0",
    ),
    # Respawning after an earlier shot resets the rifle lift despite
    # the held aim input. Keep the third shot, once assets have streamed.
    "raise": {
        **controls(
            "135;135;135",
            3,
            -8,
            36,
            FC_PARADE_ADS="1",
            FC_PARADE_DEATH="8",
            FC_PARADE_FALL="chest,0",
        ),
        "FC_SHOT_SETTLE": "36",
    },
    "turn": controls(
        "240", 4, -6, 150, FC_PARADE_PLAN="0.5:0:0;0.9:0:100;1.6:1.4:0;1.5:0:0"
    ),
}

FACE = {
    "near": (1.1, "180;150;125", ""),
    "far": (3, "180;150;125", ""),
    "jaw": (1.1, "180;150", "jawOpen=0.6"),
    "smile": (
        1.1,
        "180;150",
        "mouthSmileLeft=0.7,mouthSmileRight=0.7,cheekSquintLeft=0.4,cheekSquintRight=0.4",
    ),
    "blink": (1.1, "180;150", "eyeBlinkLeft=1,eyeBlinkRight=1"),
}


def faces(trees, binaries, hashes, cfg, scratch, out, manifest):
    sheet = Image.new("RGB", (6 * 360, 4 * 392), "#121c27")
    draw = ImageDraw.Draw(sheet)
    font = ImageFont.load_default(size=17)
    offset = 0
    traces = [[], []]
    for name, (distance, turns, shape) in FACE.items():
        inputs = controls(turns, distance, 0, 1, 2, FC_FACE=shape)
        manifest["inputs"][name] = inputs
        for side, label in enumerate(LABELS):
            directory = scratch / f"{label}-{name}"
            capture(directory, trees[side], binaries[side], cfg, inputs)
            expected = [f"shot-{i}.png" for i in range(len(turns.split(";")))]
            if sorted(p.name for p in directory.glob("shot-*.png")) != expected:
                raise ValueError(f"Unmatched face images for {directory.name}")
            trace = directory / "trace.jsonl"
            if trace.exists():
                rows = [json.loads(line) for line in trace.read_text().splitlines()]
                if [r["image"] for r in rows] != expected:
                    raise ValueError(f"Unmatched face trace for {directory.name}")
                traces[side].extend(rows)
            for i, angle in enumerate(turns.split(";")):
                with Image.open(directory / f"shot-{i}.png") as im:
                    w, h = im.size
                    box = (
                        (0.46, 0.46, 0.54, 0.6022)
                        if name == "far"
                        else (0.352, 0.43, 0.586, 0.847)
                    )
                    x, y = (
                        360 * ((offset + i) % 6),
                        392 * (2 * ((offset + i) // 6) + side),
                    )
                    tile = im.crop(
                        tuple(round(a * b) for a, b in zip(box, [w, h, w, h]))
                    )
                    sheet.paste(
                        tile.resize((360, 360), Image.Resampling.LANCZOS), (x, y + 32)
                    )
                    draw.text(
                        (x + 8, y + 5),
                        f"{label}  {hashes[side][:8]}  {name}  {angle}°",
                        fill=["#ffbf69", "#68e0bc"][side],
                        font=font,
                    )
        offset += len(turns.split(";"))
    manifest["faces"] = {
        "traced": [bool(t) for t in traces],
        "sync": synchronized(traces)
        if any(traces)
        else "Scripted requests and frame names only.",
    }
    sheet.save(out / "faces.png")


def motion(name, trees, binaries, hashes, cfg, scratch, out, manifest):
    folder = out / name
    folder.mkdir()
    inputs = CASES[name]
    manifest["inputs"][name] = inputs
    directories = []
    rows = []
    for label, tree, binary in zip(LABELS, trees, binaries):
        directory = scratch / f"{label}-{name}"
        capture(directory, tree, binary, cfg, inputs)
        directories.append(directory)
        if (directory / "trace.jsonl").exists():
            rows.append(
                pack(
                    directory,
                    folder / label,
                    shot=2 if name == "raise" else 0,
                    torso=tree / "assets/kit/torso.glb",
                )[1]
            )
        else:
            rows.append(None)
    manifest[name] = compare(folder, directories, hashes, rows)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("baseline")
    parser.add_argument("candidate")
    parser.add_argument("out", type=Path)
    parser.add_argument("--case", choices=[*CASES, "faces"], action="append")
    args = parser.parse_args()
    hashes = [revision(args.baseline), revision(args.candidate)]
    cfg = settings()
    out = args.out.resolve()
    out.mkdir(parents=True)
    (ROOT / "tmp").mkdir(exist_ok=True)
    with tempfile.TemporaryDirectory(dir=ROOT / "tmp") as work:
        scratch = Path(work)
        trees = [scratch / label for label in LABELS]
        binaries = [build(sha, tree) for sha, tree in zip(hashes, trees)]
        manifest = {
            "settings": cfg,
            "inputs": {},
            "builds": {
                label: {
                    "sha": sha,
                    "executable_sha256": fingerprint(tree),
                }
                for label, sha, tree in zip(LABELS, hashes, trees)
            },
        }
        for name in dict.fromkeys(args.case or ["death", "walk"]):
            if name == "faces":
                faces(trees, binaries, hashes, cfg, scratch, out, manifest)
            else:
                motion(name, trees, binaries, hashes, cfg, scratch, out, manifest)
            (out / "manifest.json").write_text(json.dumps(manifest, indent=2) + "\n")
            index(out, manifest)
    print(out / "index.html")


if __name__ == "__main__":
    main()
