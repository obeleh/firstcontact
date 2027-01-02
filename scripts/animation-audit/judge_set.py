# /// script
# requires-python = ">=3.11"
# dependencies = ["pillow>=10.1"]
# ///
"""Recapture the round 23 views, unbroken takes and blind packet. Never runs a judge."""

import argparse
import hashlib
import json
import os
import random
import subprocess as sp
import sys
import tempfile
import time
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path

from PIL import Image, ImageDraw

sys.dont_write_bytecode = True
from blind import check_local, packet
from compare import ROOT, SLOT, capture, controls, revision, settings
from sequence import ACTIONS, ACTORS, JUDGE, VIEWS, encode, record


def still(turns, distance, pitch, *, first=0, count=1, height=1.8, **extra):
    # Even single stills need FC_SHOT_FRAMES to enable the manual clock.
    env = controls(turns, distance, pitch, 1, first, **extra)
    env.update(
        FC_SHOT_SETTLE="300",
        FC_PARADE_COUNT=str(count),
        FC_SHOT_GAIT=f"0,{height},0,{distance}",
        FC_PARADE_X="0",
    )
    return env


def motion(turn, distance, frames, *, speed=0, pitch=-6, first=0, x=0, **extra):
    env = controls(str(turn), distance, pitch, frames, first, **extra)
    env.update(
        FC_SHOT_GAIT=f"{speed},1.75,0,{distance}",
        FC_PARADE_X=str(x),
        FC_PARADE_MOVE="1",
    )
    return env


def face(shape):
    return still("180;150", 0.9, 0, first=2, FC_FACE=shape)


# Keep repeated final angles for matching the old tile numbers.
BODY = (0.25, 0.1, 0.75, 0.95)
CROUCH = (0.25, 0.2, 0.75, 0.95)
PRONE = (0.15, 0.3, 0.85, 0.85)
GLASS = (0.25, 0.05, 0.75, 0.9)
FACE = (0.3, 0.1, 0.7, 0.8)
STAGGER = (0.2, 0.05, 0.8, 0.95)
ANGLES = "180;135;90;0;0"
BINOS = {"FC_SHOT_BINOCULARS": "1", "FC_PARADE_ADS": "1"}
HITS = {"FC_SHOT_HITBOXES": "1"}
TRACK = {"FC_PARADE_TRACK": "1"}
GHOST = {"FC_PARADE_REFERENCE": "m_turn_left_90"}
FALL = {"x": -0.9, "pitch": -12, "FC_PARADE_DEATH": "80"}

# Output stem -> tile height and (crop, controls) per row.
STILLS = {
    "variants": (
        420,
        [
            *((BODY, still(ANGLES, 2.6, -6, first=i)) for i in range(3)),
            ((0.1, 0.2, 0.9, 0.8), still("160;160", 8, -4, count=3)),
        ],
    ),
    "stances": (
        420,
        [
            (CROUCH, still("90;135;180;0;0", 2.4, -15, height=1.25)),
            (PRONE, still("90;135;180;0;0", 2.6, -25, height=0.5)),
        ],
    ),
    "hitboxes-crouch-prone": (
        420,
        [
            (CROUCH, still("90;135;180;180", 2.4, -12, height=1.25, **HITS)),
            (PRONE, still("90;90", 2.6, -20, height=0.5, **HITS)),
        ],
    ),
    "binoculars": (
        420,
        [
            (GLASS, still("180;135;90;90", 1.8, -3, FC_SHOT_BINOCULARS="1")),
            (GLASS, still("180;135;90;90", 1.8, -3, **BINOS)),
            (GLASS, still("135;135", 1.8, -3, **BINOS, **HITS)),
        ],
    ),
    "ghillie-head": (560, [((0.2, 0, 0.8, 0.9), still(ANGLES, 1.2, -2, first=1))]),
    "prone-boots": (
        560,
        [((0.1, 0.1, 0.9, 0.95), still("20;340;340", 1.6, -35, height=0.4))],
    ),
    "helmet-back": (560, [((0.2, 0, 0.8, 0.8), still("300;320;320", 1.3, 0, **BINOS))]),
    "wrist": (560, [((0.2, 0.05, 0.8, 0.9), still("90;135;135", 1.2, -4))]),
    "face-in-game": (
        560,
        [
            (FACE, still("180;150;150", 0.9, 0, first=2)),
            (FACE, still("180;150", 0.9, 0, first=2, FC_PARADE_FLINCH="head,0")),
            (FACE, still("180;180", 0.9, 0)),
        ],
    ),
    "face-shapes": (
        560,
        [
            (FACE, face("jawOpen=0.6")),
            (
                FACE,
                face(
                    "mouthSmileLeft=0.7,mouthSmileRight=0.7,cheekSquintLeft=0.4,cheekSquintRight=0.4"
                ),
            ),
            (
                FACE,
                face(
                    "browDownLeft=0.8,browDownRight=0.8,eyeSquintLeft=0.6,eyeSquintRight=0.6,"
                    "mouthStretchLeft=0.5,mouthStretchRight=0.5,jawOpen=0.25"
                ),
            ),
            (FACE, still("180;150", 0.9, 0, FC_FACE="jawOpen=0.5")),
        ],
    ),
    "stagger": (
        420,
        [
            (STAGGER, still("90;135", 2.6, -8, FC_PARADE_FLINCH="chest,270")),
            (STAGGER, still("180;225", 2.6, -8, FC_PARADE_FLINCH="chest,90")),
        ],
    ),
    "ready-stance": (
        560,
        [((0.1, 0.15, 0.9, 0.9), still("90;150;150", 3.2, -8, count=3))],
    ),
    "sixteen": (900, [((0, 0, 1, 1), still("150;150", 12, -4, count=16))]),
    "antenna": (
        640,
        [((0.15, 0, 0.85, 0.8), still("0;300;300", 1.5, 2, FC_SHOT_BINOCULARS="1"))],
    ),
}

# Output stem -> controls, sampling interval, columns, crop.
WIDE = (0.2, 0.15, 0.8, 0.95)
MOTION = {
    "face-motion": (motion(180, 0.9, 120, first=2), 4, 6, (0.38, 0.3, 0.62, 0.74)),
    "walk-motion": (motion(270, 3.5, 60, speed=1.4), 4, 5, WIDE),
    "run-motion": (motion(270, 4.5, 45, speed=3.5), 3, 5, WIDE),
    "walk-front-motion": (motion(180, 4, 40, speed=1.4, **TRACK), 4, 5, WIDE),
    "death-front": (
        motion(150, 3.2, 90, FC_PARADE_FALL="chest,0", **FALL),
        6,
        5,
        (0, 0.35, 0.6, 0.9),
    ),
    "death-back": (
        motion(150, 3.2, 90, FC_PARADE_FALL="chest,180", **FALL),
        6,
        5,
        WIDE,
    ),
    "death-side": (
        motion(90, 3.2, 90, x=-1.3, FC_PARADE_DEATH="80", FC_PARADE_FALL="chest,90"),
        6,
        5,
        WIDE,
    ),
    "ghillie-run": (motion(270, 2.6, 50, speed=3.5, first=1, **TRACK), 3, 5, WIDE),
    "ghillie-wind": (motion(150, 1.4, 40, first=1), 3, 5, (0.3, 0, 0.7, 0.75)),
    "ghillie-approach": (motion(180, 5, 60, first=1, speed=1.4, **TRACK), 4, 5, WIDE),
    "turn-ghost": (motion(90, 3.5, 75, x=0.65, **GHOST), 4, 5, WIDE),
    "turn-in-place": (motion(180, 3, 45, FC_PARADE_SPIN="70"), 3, 5, WIDE),
    "aim-sweep": (
        motion(150, 3, 60, FC_PARADE_SPIN="40", FC_PARADE_ADS="1"),
        4,
        5,
        WIDE,
    ),
    "walk-feet": (
        motion(270, 2, 40, speed=1.4, pitch=-13, x=-0.7, **TRACK),
        2,
        5,
        (0.2, 0.72, 0.5, 1),
    ),
    "turn-feet": (
        motion(180, 2.2, 60, pitch=-14, x=-0.7, **TRACK, **GHOST),
        3,
        5,
        (0.1, 0.3, 0.55, 1),
    ),
    "start-turn-stop": (
        motion(240, 4, 150, FC_PARADE_PLAN="0.5:0:0;0.9:0:100;1.6:1.4:0;1.5:0:0"),
        5,
        6,
        WIDE,
    ),
}


def frames(raw, env):
    n = int(env["FC_SHOT_FRAMES"])
    last = int(env["FC_SHOT_SETTLE"])
    names = [f"shot-0-{i:04}.png" for i in range(last - n + 1, last)]
    names.extend(
        f"shot-{i}.png" for i, _ in enumerate(env["FC_PARADE_TURN"].split(";"))
    )
    if set(raw.glob("shot-*.png")) != {raw / name for name in names}:
        raise ValueError(
            f"{raw.name} expected {len(names)} frames including final still"
        )
    return [raw / name for name in names]


def tile(path, box, height=None):
    with Image.open(path) as im:
        if im.size != (2560, 1440):
            raise ValueError(f"Unexpected size {im.size} for {path}")
        crop = im.crop(tuple(int(k * s) for k, s in zip(box, im.size * 2, strict=True)))
    aspect = crop.width / crop.height
    return crop.resize(
        (int(height * aspect), height) if height else (480, int(480 / aspect))
    )


def sheet(rows, path):
    width = max(sum(t.width for t in row) for row in rows)
    height = rows[0][0].height
    page = Image.new("RGB", (width, height * len(rows)))
    for i, row in enumerate(rows):
        x = 0
        for t in row:
            page.paste(t, (x, i * height))
            x += t.width
    page.save(path)


def render(out, game, cfg, name):
    start = time.monotonic()
    rows = []
    moving = name in MOTION
    if moving:
        env, every, cols, box = MOTION[name]
        sources = [(box, env)]
    else:
        height, sources = STILLS[name]
    for j, (box, env) in enumerate(sources):
        label = f"{name}-{j + 1}"
        with tempfile.TemporaryDirectory(dir=ROOT / "tmp") as scratch:
            raw = Path(scratch) / label
            try:
                capture(raw, ROOT, game, cfg, env)
            finally:
                log = raw / "game.log"
                if log.exists():
                    (out / "logs" / f"{label}.log").write_bytes(log.read_bytes())
            images = frames(raw, env)
            if moving:
                tiles = []
                for i in range(0, len(images), every):
                    t = tile(images[i], box)
                    ImageDraw.Draw(t).text((8, 8), f"{i / 30:.2f} s", fill="yellow")
                    tiles.append(t)
                rows = [tiles[i : i + cols] for i in range(0, len(tiles), cols)]
                timeline = [
                    {"frame": 151 + i, "image": p.name} for i, p in enumerate(images)
                ]
                encode(raw, timeline, out / "motion" / f"{name}.mp4")
            else:
                rows.append([tile(p, box, height) for p in images])
            if j == len(sources) - 1:
                sheet(rows, out / f"{name}.png")
    elapsed = round(time.monotonic() - start, 2)
    print(f"{name}.png {elapsed}s", flush=True)
    return elapsed


def run_sequence(out, game):
    start = time.monotonic()
    record(out / "sequence", game, {"": JUDGE}, ACTORS, VIEWS)
    return round(time.monotonic() - start, 2)


def run_actions(out, game):
    start = time.monotonic()
    record(out / "actions", game, ACTIONS, ["rifleman"], VIEWS)
    return round(time.monotonic() - start, 2)


def write_prompt(out, refs):
    template = Path(__file__).with_name("judge.md").read_text()
    rubric = Path(__file__).with_name("rubric.md").read_text()
    prompt = (
        template.replace("@RUBRIC@", rubric)
        .replace("@ROOT@", str(out))
        .replace("@REFS@", str(refs))
    )
    (out / "prompt.md").write_text(prompt)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("out", type=Path, help="New folder in local ignored scratch")
    parser.add_argument("--refs", type=Path, default=SLOT.parents[1] / "gasp-ref")
    parser.add_argument(
        "--actions-only",
        action="store_true",
        help="Only the twelve row 4.4 observer takes",
    )
    args = parser.parse_args()
    out, refs = args.out.resolve(), args.refs.resolve()
    os.chdir(ROOT)
    cfg = settings()
    required = [SLOT]
    if not args.actions_only:
        required.extend(
            refs / f for f in ("pivot.png", "coat.png", "traverse.png", "gasp.mp4")
        )
    for path in required:
        if not path.is_file():
            parser.error(f"Missing local dependency {path}")
    check_local(out)
    if out.exists():
        parser.error(f"Choose a fresh output folder, {out} exists")
    (ROOT / "tmp").mkdir(exist_ok=True)
    start = time.monotonic()
    commit = revision("HEAD")
    sp.run(
        [
            "cargo",
            "build",
            "--locked",
            "--release",
            "--bin",
            "first-contact",
            "--target-dir",
            ROOT / "target",
        ],
        env={**os.environ, "FC_ANIMATION_TRACE": "1"},
        check=True,
    )
    game = sp.check_output(
        ["scripts/background-app.sh", ROOT / "target/release/first-contact"], text=True
    ).strip()
    if args.actions_only:
        run_actions(out, game)
        print(out / "actions/index.html")
        return
    with Path(game).open("rb") as binary:
        digest = hashlib.file_digest(binary, "sha256").hexdigest()
    timings = {"build": round(time.monotonic() - start, 2)}
    out.mkdir(parents=True)
    (out / "motion").mkdir()
    (out / "logs").mkdir()
    manifest = {
        "commit": commit,
        "binary": digest,
        "stills": STILLS,
        "motion": MOTION,
        "seconds": timings,
    }

    def save():
        (out / "manifest.json").write_text(json.dumps(manifest, indent=2))

    save()
    # Reserve no slots during CPU work. Each game process acquires its own.
    begin = time.monotonic()
    with ThreadPoolExecutor(max_workers=4) as pool:
        seq = pool.submit(run_sequence, out, game)
        actions = pool.submit(run_actions, out, game)
        jobs = {k: pool.submit(render, out, game, cfg, k) for k in [*STILLS, *MOTION]}
        timings["sheets"] = {name: job.result() for name, job in jobs.items()}
        timings["sequence"] = seq.result()
        timings["actions"] = actions.result()
    timings["capture_wall"] = round(time.monotonic() - begin, 2)
    save()
    for folder in ("sequence", "actions"):
        run = json.loads((out / folder / "manifest.json").read_text())
        if run["commit"] != commit or run["binary"] != digest:
            raise RuntimeError(f"Mismatched {folder} recording")
    with Path(game).open("rb") as binary:
        if (
            revision("HEAD") != commit
            or settings() != cfg
            or hashlib.file_digest(binary, "sha256").hexdigest() != digest
        ):
            raise RuntimeError("Revision, game or settings changed during recording")
    begin = time.monotonic()
    packet(out, refs, "blind", random.SystemRandom())
    timings["blind"] = round(time.monotonic() - begin, 2)
    write_prompt(out, refs)
    timings["total"] = round(time.monotonic() - start, 2)
    save()
    print(out / "prompt.md", timings["total"], "seconds")


if __name__ == "__main__":
    main()
