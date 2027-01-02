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
import runpy
import shutil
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

# Each game process runs under a shared GPU slot helper: FC_GPU_SLOT, or
# tmp/scripts/gpu-slot.sh in this checkout. It takes the command to run.
SLOT = Path(os.environ.get("FC_GPU_SLOT") or ROOT / "tmp/scripts/gpu-slot.sh")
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
        sp.run(
            [ROOT / "scripts/animation-audit/build.sh", sha, dest, dest.name],
            check=True,
        )
    return sp.check_output(
        ["scripts/background-app.sh", "./first-contact"], cwd=dest, text=True
    ).strip()


def fingerprint(path):
    with path.open("rb") as binary:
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


# Require these transitions on each side, even when their timings differ.
REQUIRED = {
    "sequence": {"stop", "turn", "raise", "reload", "death"},
    "movement": {"start", "stop", "reversal"},
    "stairs": {"stair"},
    "crawl": {"hit"},
    "throw": {"throw"},
}
# Judge-set motion sheets. Scripted controls alone drive them, so they also
# compare a baseline that predates traces. The judge set's A/B adds these.
SHEETS = ("start-turn-stop", "death-front", "death-back", "death-side")
JUDGE_AB = (*SHEETS, "raise", "faces")


def scenarios(trees, names, actor, view, manifest):
    # Load the trusted candidate's definitions once. This also lets a newer
    # candidate supply its own action track before this checkout has it.
    default = names is None
    names = list(dict.fromkeys(names or REQUIRED))
    if set(names) & REQUIRED.keys():
        script = "scripts/animation-audit/sequence.py"
        seq = runpy.run_path(str(trees[1] / script))
        cases = dict(
            seq["ADVERSARIAL"],
            sequence=seq["JUDGE"],
            stairs=seq["terrain_case"]("stairs"),
            **seq.get("ACTIONS", {}),
        )
        if "throw" in names and (
            "throw" not in cases
            or "throw" not in runpy.run_path(str(trees[0] / script)).get("ACTIONS", {})
        ):
            if not default:
                raise ValueError("Throw requires remote actions on both commits")
            manifest["unavailable"] = ["Throw requires remote actions on both commits"]
            print(manifest["unavailable"][0], file=sys.stderr)
            names = [name for name in names if name != "throw"]
    for name in names:
        if name in REQUIRED:
            case = cases[name]
            angle = view
            if name == "stairs":
                angle = "side"
            elif name in ("movement", "crawl") and angle == "side":
                angle = "difficult"
            env = seq["inputs"](case, actor, angle)
            slug = seq["TERRAIN"][name][0] if "terrain" in case else "range"
            # The action verifier enforces today's release choreography.
            # Compare the actual transitions even if the old build released early.
            if name == "throw":
                case = {**case, "track": {"grenade": case["track"]["grenade"]}}
            yield name, env, slug, (seq["verify"], case)
        elif name in SHEETS or name == "turn":
            from judge_set import MOTION

            yield (
                name,
                MOTION["start-turn-stop" if name == "turn" else name][0],
                "range",
                None,
            )
        else:
            yield name, CASES.get(name), "range", None


def verify_take(rows, env, check):
    verify, case = check
    verify(rows, case)
    if "grenade" in case["track"]:
        trigger = case["track"]["grenade"][-1]
        if not (
            rows[trigger - 1]["handling"]["charge"] >= 0.95
            and any(r["handling"]["through"] > 0 for r in rows[trigger:])
        ):
            raise ValueError("Missing charged throw or follow-through")
    for r in rows:
        if not (
            r["camera"]
            and r["camera"]["pose"]
            and r["camera"]["fov"]
            and len(r["input"]["speed"]) == 3
            and r["frame"] == 151 + r["index"]
        ):
            raise ValueError(f"Missing camera, velocity or clock at #{r['frame']}")
        for key in (
            "FC_SHOT_GAIT",
            "FC_PARADE_TURN",
            "FC_PARADE_PLAN",
            "FC_PARADE_SEQUENCE",
            "FC_PARADE_GROUND",
            "FC_PARADE_DEATH",
            "FC_PARADE_FALL",
            "FC_PARADE_FLINCH",
            "FC_PARADE_LIMP",
        ):
            if r["intent"].get(key) != env.get(key):
                raise ValueError(f"Unexpected {key} at #{r['frame']}")


def motion(
    spec, trees, binaries, hashes, cfg, scratch, out, manifest, candidate_maps=False
):
    name, inputs, slug, check = spec
    inputs = {"FC_SHOT_WEATHER": "day,clear,sun50", **inputs}
    folder = out / name
    folder.mkdir()
    manifest["inputs"][name] = inputs
    files = [tree / f"assets/maps/{slug}.map.json" for tree in trees]
    maps = [fingerprint(f) for f in files]
    if maps[0] != maps[1]:
        if not candidate_maps:
            raise ValueError(f"Different {slug} map data")
        # Only the archived baseline tree changes. Record what it shipped.
        if trees[0] == ROOT:
            raise ValueError("The baseline must be an archived tree")
        shutil.copyfile(files[1], files[0])
        manifest.setdefault("baseline_maps", {})[slug] = maps[0]
    directories = []
    tracks = []
    actor = 1 + int(inputs["FC_PARADE_FIRST"])
    for label, tree, binary in zip(LABELS, trees, binaries):
        directory = scratch / f"{label}-{name}"
        print(f"Recording {name} · {label}", flush=True)
        capture(directory, tree, binary, cfg, inputs, slug)
        directories.append(directory)
        if not check and not (directory / "trace.jsonl").exists():
            tracks.append(None)
            continue
        rows = pack(
            directory,
            folder / label,
            shot=2 if name == "raise" else 0,
            torso=tree / "assets/kit/torso.glb",
            actor=actor,
        )[actor]
        if check:
            verify_take(rows, inputs, check)
        tracks.append(rows)
    info = compare(folder, directories, hashes, tracks, REQUIRED.get(name, ()))
    info.update(
        map=slug,
        map_sha256=maps[0],
        matched_frames=len(tracks[0]) if all(tracks) else 0,
    )
    manifest[name] = info


def run(trees, binaries, hashes, cfg, out, manifest, names, actor, view, **options):
    """Record each case on both builds into out, updating the index as it goes."""
    scratch = trees[0].parent
    if not (trees[0] / "src/trace.rs").exists():
        note = "The baseline predates traces. Event times come from the candidate."
        manifest["unavailable"] = [*manifest.get("unavailable", []), note]
    for spec in scenarios(trees, names, actor, view, manifest):
        with tempfile.TemporaryDirectory(dir=scratch) as raw:
            if spec[0] == "faces":
                faces(trees, binaries, hashes, cfg, Path(raw), out, manifest)
            else:
                motion(
                    spec,
                    trees,
                    binaries,
                    hashes,
                    cfg,
                    Path(raw),
                    out,
                    manifest,
                    **options,
                )
        (out / "manifest.json").write_text(json.dumps(manifest, indent=2) + "\n")
        index(out, manifest)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("baseline")
    parser.add_argument("candidate")
    parser.add_argument("out", type=Path)
    parser.add_argument(
        "--case",
        choices=[*REQUIRED, *SHEETS, "turn", *CASES, "faces"],
        action="append",
        help="Repeat to select takes. Default: all event sequences.",
    )
    parser.add_argument(
        "--judge-set",
        action="store_true",
        help="The judge set's A/B: its motion sheets, the raise and the faces",
    )
    parser.add_argument(
        "--candidate-maps",
        action="store_true",
        help="Render the baseline on the candidate's map data when they differ",
    )
    parser.add_argument(
        "--actor", choices=["rifleman", "veteran", "ghillie"], default="rifleman"
    )
    parser.add_argument("--view", choices=["gameplay", "side", "close"], default="side")
    args = parser.parse_args()
    if args.judge_set and args.case:
        parser.error("Choose --judge-set or --case")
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
                    "executable_sha256": fingerprint(tree / "first-contact"),
                }
                for label, sha, tree in zip(LABELS, hashes, trees)
            },
        }
        names = list(JUDGE_AB) if args.judge_set else args.case
        if names is None and not (trees[0] / "src/trace.rs").exists():
            parser.error(
                "The baseline predates traces. Use --judge-set or choose --case "
                "from the sheets, raise or faces, which need no trace."
            )
        run(
            trees,
            binaries,
            hashes,
            cfg,
            out,
            manifest,
            names,
            args.actor,
            args.view,
            candidate_maps=args.candidate_maps,
        )
    print(out / "index.html")


if __name__ == "__main__":
    main()
