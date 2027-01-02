# /// script
# requires-python = ">=3.11"
# dependencies = ["pillow>=10.1"]
# ///
"""Prepare a local-only, label-blind packet from a judge set. No GPU or judge."""

import argparse
import json
import random
import subprocess as sp
from pathlib import Path

from PIL import Image, ImageDraw, ImageFont

ROOT = Path(__file__).resolve().parents[2]
# Take, offset, reference offset, duration in tenths of a second. Avoid cuts
# between characters. Shared phases only: the range has no box-vault input.
MOVES = {
    "pivot-turn": ("sequence/rifleman-close/take.mp4", 14, 36, 22),
    "start-stop": ("motion/start-turn-stop.mp4", 11, 43, 26),
    "turn-follow-through": ("sequence/ghillie-side/take.mp4", 13, 71, 23),
    "traverse": ("sequence/veteran-gameplay/take.mp4", 0, 110, 25),
}
AXES = (
    "contact",
    "weight",
    "responsiveness",
    "military_posture",
    "expression",
    "continuity",
)


def assignments(rng):
    order = list(MOVES)
    rng.shuffle(order)
    sides = list("ABAB")
    rng.shuffle(sides)
    return list(zip(order, sides, strict=True))


def clip(source, start, duration, dest, reference):
    # Remove trailer captions and HUD corners. Preserve real time, aspect and
    # colour. Re-encode both sides identically without audio or source tags.
    crop = "1344:756:288:324" if reference else "2048:1152:256:144"
    sp.run(
        [
            "ffmpeg",
            "-v",
            "error",
            "-nostdin",
            "-ss",
            str(start / 10),
            "-i",
            source,
            "-map",
            "0:v:0",
            "-map_metadata",
            "-1",
            "-map_chapters",
            "-1",
            "-an",
            "-vf",
            f"fps=30,crop={crop},scale=960:540:out_color_matrix=bt709,setsar=1",
            "-color_range",
            "tv",
            "-colorspace",
            "bt709",
            "-color_trc",
            "bt709",
            "-color_primaries",
            "bt709",
            "-frames:v",
            str(3 * duration),
            "-c:v",
            "libx264",
            "-threads",
            "4",
            "-crf",
            "16",
            "-preset",
            "veryfast",
            "-pix_fmt",
            "yuv420p",
            "-movflags",
            "+faststart",
            dest,
        ],
        check=True,
    )
    # Decode the entire result. A short source must fail even when ffmpeg
    # exits successfully. The sheet indexes the actual distributed frames.
    data = sp.check_output(
        [
            "ffmpeg",
            "-v",
            "error",
            "-xerror",
            "-nostdin",
            "-i",
            dest,
            "-vf",
            "scale=384:216",
            "-pix_fmt",
            "rgb24",
            "-f",
            "rawvideo",
            "pipe:1",
        ]
    )
    stride = 384 * 216 * 3
    if len(data) != 3 * duration * stride:
        raise ValueError(f"Incomplete clip {dest}")
    page = Image.new("RGB", (384 * 5, 240 * ((duration + 4) // 5)), "#141a20")
    draw = ImageDraw.Draw(page)
    font = ImageFont.load_default(size=16)
    for i in range(duration):
        offset = 3 * i * stride
        tile = Image.frombytes("RGB", (384, 216), data[offset : offset + stride])
        x, y = 384 * (i % 5), 240 * (i // 5)
        page.paste(tile, (x, y))
        draw.text(
            (x + 8, y + 218), f"{dest.stem}   {i / 10:.1f} s", font=font, fill="white"
        )
    page.save(dest.with_suffix(".jpg"), quality=93)


def blind_rubric():
    """The shared axes and gate. The named categories follow a marker."""
    text = Path(__file__).with_name("rubric.md").read_text()
    return text.split("<!-- The blind pass stops here.")[0].rstrip() + "\n"


def check_local(dest):
    """Refuse to put reference cuts into a trackable Git directory."""
    dest = dest.resolve()
    parent = next(p for p in (dest, *dest.parents) if p.is_dir())
    if sp.run(
        ["git", "rev-parse", "--show-toplevel"],
        cwd=parent,
        capture_output=True,
        check=False,
    ).returncode:
        return
    if sp.run(
        ["git", "check-ignore", "-q", str(dest) + "/"], cwd=parent, check=False
    ).returncode:
        raise ValueError(f"Local reference cuts require ignored output under {dest}")


def key_file(root, name="blind"):
    """The key lives beside the set, never inside it: the named judge reads
    everything under the set's root."""
    return root.parent / f"{root.name}-{name}-key.json"


def check_sealed(root):
    """Fail when a blind key or anything else that unblinds is under root."""
    leaks = sorted(
        p.relative_to(root).as_posix()
        for p in root.rglob("*")
        if p.name.endswith("key.json") or p.name.startswith("blind-out")
    )
    if leaks:
        raise ValueError(f"Move these out of the named packet {root}: {leaks}")


def packet(root, refs, name, rng):
    root = root.resolve()
    folder = root / name
    key_path = key_file(root, name)
    if key_path.exists():
        raise FileExistsError(key_path)
    check_local(folder)
    folder.mkdir()
    key, scores = {}, {}
    for i, (move, side) in enumerate(assignments(rng), 1):
        pair = f"{i:02}-{move}"
        take, start, ref_start, duration = MOVES[move]
        key[pair] = {
            "candidate": side,
            "take": take,
            "start_s": start / 10,
            "reference": "gasp.mp4",
            "reference_start_s": ref_start / 10,
            "duration_s": duration / 10,
        }
        scores[pair] = {}
        for label in "AB":
            reference = label != side
            source = refs / "gasp.mp4" if reference else root / take
            clip(
                source,
                ref_start if reference else start,
                duration,
                folder / f"{pair}-{label}.mp4",
                reference,
            )
            scores[pair][label] = {
                "scores": dict.fromkeys(AXES),
                "unseen": [],
                "evidence": [],
                "plausibility": None,
                "violations": [],
            }
    (folder / "scores.json").write_text(
        json.dumps({"pairs": scores, "lowest": {}}, indent=2)
    )
    rubric = blind_rubric()
    prompt = (
        """Review only the files in this folder, read-only. Work from scores.json.
Each pair has sides A and B. Open both matching .jpg sheets and .mp4 files.
Review independently before discussing differences. Do not infer identity or
consult named references, other folders, prior scores, manifests or a key.
Ignore rendering style, debug trails, captions and the camera operator's gear.
The sheets sample every third frame of the silent 30 fps clips, left to right.
Check apparent violations in the video at 1x, 0.25x and on adjacent frames.

Compare the braking plant and redirection, acceleration and deceleration,
garment follow-through and travel over changing ground. Speeds, loadouts,
turn angles, camera angles and obstacles differ. A braking pivot may have
no rest interval. Mark unmatched starts, stops, obstacle clearances and any
hidden contact or expression unseen. Compare only shared phases.

"""
        + rubric
        + """
Return one JSON object following scores.json in your reply. Leave files unchanged.
For every side fill all six scores independently, list unseen details and reasons,
cite filenames, times and observable evidence, and record the plausibility
verdict and each violation. For each axis put the lowest observed score,
pair, side and time in lowest. Preserve ties. Never pool sides or infer a winner
where a phase is missing. Do not revise these results after seeing named footage.
"""
    )
    (folder / "prompt.md").write_text(prompt)
    key_path.write_text(json.dumps(key, indent=2))
    print(folder / "prompt.md")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("root", type=Path)
    parser.add_argument("--refs", type=Path, default=ROOT / "tmp/gasp-ref")
    parser.add_argument(
        "--name", default="blind", help="Fresh packet name within the set"
    )
    args = parser.parse_args()
    if not args.name or Path(args.name).name != args.name or args.name == "..":
        parser.error("Use a single folder name")
    packet(args.root, args.refs, args.name, random.SystemRandom())


if __name__ == "__main__":
    main()
