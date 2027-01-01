#!/usr/bin/env python3
"""Vendor the face data the ARKit face shapes and the mouth are made from.

Downloads, at pinned commits, into assets-src/makehuman/ (CC0):

- faceunits01/*.target: the 52 ARKit blend shapes on the MakeHuman HM08
  base mesh (makehumancommunity/extra-targets, CC0). Each line is
  `index dx dy dz` in decimetres, facing +Z.
- faceunits01.json: the pack's own list of those targets.
- base.obj: the HM08 base mesh the targets are offsets of (makehuman, CC0).
- face-poseunits.bvh and face-poseunits.json: the 60 face pose units of
  the MakeHuman default rig (makehuman, CC0), for the rest pose.

and into assets-src/ict-facekit/ (MIT, see its LICENSE):

- generic_neutral_mesh.obj and jawOpen.obj: the ICT Face Model Light's
  neutral head and its jawOpen shape (ICT-VGL/ICT-FaceKit), for the mouth
  socket, gums, tongue and teeth (scripts/add-mouth-interior.py).

SOURCES.json records where each file came from and its SHA-256. The
download refuses a file whose hash has changed upstream.

    uv run --no-project python scripts/fetch-face-sources.py          # download
    uv run --no-project python scripts/fetch-face-sources.py --check  # verify only

`--check` needs no network: it verifies every hash and that the target set
is exactly the 52 ARKit names.
"""

import hashlib
import json
import sys
import urllib.request
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
OUT = ROOT / "assets-src" / "makehuman"

# The 52 ARKit blend shapes, in Apple's ARFaceAnchor.BlendShapeLocation order.
ARKIT = (
    "eyeBlinkLeft eyeLookDownLeft eyeLookInLeft eyeLookOutLeft eyeLookUpLeft eyeSquintLeft eyeWideLeft "
    "eyeBlinkRight eyeLookDownRight eyeLookInRight eyeLookOutRight eyeLookUpRight eyeSquintRight eyeWideRight "
    "jawForward jawLeft jawRight jawOpen "
    "mouthClose mouthFunnel mouthPucker mouthLeft mouthRight mouthSmileLeft mouthSmileRight "
    "mouthFrownLeft mouthFrownRight mouthDimpleLeft mouthDimpleRight mouthStretchLeft mouthStretchRight "
    "mouthRollLower mouthRollUpper mouthShrugLower mouthShrugUpper mouthPressLeft mouthPressRight "
    "mouthLowerDownLeft mouthLowerDownRight mouthUpperUpLeft mouthUpperUpRight "
    "browDownLeft browDownRight browInnerUp browOuterUpLeft browOuterUpRight "
    "cheekPuff cheekSquintLeft cheekSquintRight noseSneerLeft noseSneerRight tongueOut"
).split()
assert len(ARKIT) == 52 and len(set(ARKIT)) == 52

EXTRA_TARGETS = ("makehumancommunity/extra-targets", "a9495580a47b79017e04dd60b00af2e1b6e6650b")
MAKEHUMAN = ("makehumancommunity/makehuman", "3c701a8e52f09e69922e8b598d23be2d7dfc49e3")

ICT = ("ICT-VGL/ICT-FaceKit", "da5f95a607f5e6b37755b38d3385d7f2853732e5")
ICT_OUT = ROOT / "assets-src" / "ict-facekit"
ICT_FILES = {
    "generic_neutral_mesh.obj": (*ICT, "FaceXModel/generic_neutral_mesh.obj"),
    "jawOpen.obj": (*ICT, "FaceXModel/jawOpen.obj"),
    "LICENSE": (*ICT, "LICENSE"),
}

FILES = {
    **{
        f"faceunits01/{name}.target": (*EXTRA_TARGETS, f"assets/faceunits01/targets/faceunits/{name}.target")
        for name in ARKIT
    },
    "faceunits01.json": (*EXTRA_TARGETS, "assets/faceunits01/packs/faceunits01.json"),
    "base.obj": (*MAKEHUMAN, "makehuman/data/3dobjs/base.obj"),
    "face-poseunits.bvh": (*MAKEHUMAN, "makehuman/data/poseunits/face-poseunits.bvh"),
    "face-poseunits.json": (*MAKEHUMAN, "makehuman/data/poseunits/face-poseunits.json"),
}


def sha256(path):
    return hashlib.sha256(path.read_bytes()).hexdigest()


def check():
    """Every vendored file is present with its recorded hash, and the
    targets are exactly the 52 ARKit shapes."""
    for out, files in ((OUT, FILES), (ICT_OUT, ICT_FILES)):
        sources = json.loads((out / "SOURCES.json").read_text())
        assert set(sources["files"]) == set(files), f"{out.name}/SOURCES.json lists other files"
        for name, entry in sources["files"].items():
            assert sha256(out / name) == entry["sha256"], f"{name} changed"
    assert (ICT_OUT / "LICENSE").read_text().startswith("MIT License"), "ICT-FaceKit is not MIT"
    targets = sorted(p.stem for p in (OUT / "faceunits01").glob("*.target"))
    assert targets == sorted(ARKIT), f"not the 52 ARKit names: {set(targets) ^ set(ARKIT)}"
    pack = json.loads((OUT / "faceunits01.json").read_text())
    assert sorted(pack) == sorted(ARKIT), "the pack lists other targets"
    assert all(entry["license"] == "CC0" for entry in pack.values()), "a target is not CC0"
    for name in ARKIT:
        lines = [l for l in (OUT / "faceunits01" / f"{name}.target").read_text().splitlines()
                 if l.strip() and not l.startswith("#")]
        assert lines and all(len(l.split()) == 4 for l in lines), f"{name}: not `index dx dy dz`"
    print(f"{len(FILES) + len(ICT_FILES)} files verified; {len(targets)} ARKit targets")


def fetch():
    fetch_set(OUT, FILES, "CC0-1.0")
    fetch_set(ICT_OUT, ICT_FILES, "MIT")
    check()


def fetch_set(OUT, FILES, license):
    old = {}
    if (OUT / "SOURCES.json").exists():
        old = json.loads((OUT / "SOURCES.json").read_text())["files"]
    files = {}
    for name, (repo, commit, path) in FILES.items():
        url = f"https://raw.githubusercontent.com/{repo}/{commit}/{path}"
        with urllib.request.urlopen(url) as response:
            data = response.read()
        digest = hashlib.sha256(data).hexdigest()
        if name in old and old[name]["sha256"] != digest:
            sys.exit(f"{name}: upstream hash changed at a pinned commit ({url})")
        dest = OUT / name
        dest.parent.mkdir(parents=True, exist_ok=True)
        dest.write_bytes(data)
        files[name] = {"repo": repo, "commit": commit, "path": path, "sha256": digest}
    (OUT / "SOURCES.json").write_text(json.dumps({"license": license, "files": files}, indent=1) + "\n")


if __name__ == "__main__":
    check() if "--check" in sys.argv else fetch()
